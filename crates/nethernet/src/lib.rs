use bedrock::network::nethernet::IdentityStore;
use bevy_app::{App, Plugin, PostUpdate, PreUpdate, Startup};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_nethernet::prelude::*;
use chorus_core::config::{AppConfigExt, ConfigSection, LevelConfig, NetworkConfig, ServerConfig};
use chorus_core::schedule::{Budget, Finish, Priority, Scheduler, Wake};
use chorus_network::bandwidth::BandwidthTracker;
use chorus_network::login::login_config;
use chorus_network::protocol::codec::PacketDirection;
use chorus_network::session::{NetworkLoad, Session, SessionLatency};
use chorus_network::transport::{DisconnectRequest, SendBatchRequest, SessionId};
use chorus_network::{NetworkPlugin, NetworkState, NetworkSystems, RawPacketReceived, motd};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::str::FromStr;
use std::time::Duration;
use tracing::{error, info};

const LAN_DISCOVERY_PORT: u16 = 7551;
const IDENTITY_PATH: &str = "nethernet.pem";
const IDENTITY_RENEWAL: Duration = Duration::from_secs(12 * 60 * 60);
const LAN: &str = "nethernet-lan";
const HTTP: &str = "nethernet-http";

struct NetherNetTask;

pub struct NetherNetPlugin;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Signaler {
    #[default]
    Http,
    Lan,
    Both,
}

impl Signaler {
    pub fn lan(self) -> bool {
        matches!(self, Self::Lan | Self::Both)
    }

    pub fn http(self) -> bool {
        matches!(self, Self::Http | Self::Both)
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct NetherNetConfig {
    pub signaler: Signaler,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_ip: Option<IpAddr>,
}

impl NetherNetConfig {
    fn media(&self, signaling: SocketAddr) -> MediaConfig {
        MediaConfig {
            media_addr: Some(SocketAddr::new(signaling.ip(), self.media_port.unwrap_or(signaling.port()))),
            advertised_ip: self.public_ip,
        }
    }
}

impl ConfigSection for NetherNetConfig {
    const NAME: &'static str = "nethernet";
}

#[derive(Resource)]
struct NetherIdentity(IdentityStore);

impl Plugin for NetherNetPlugin {
    fn build(&self, app: &mut App) {
        Scheduler::register::<NetherNetTask, _>(app.world_mut(), Priority::Io, pump);

        if !app.is_plugin_added::<NetworkPlugin>() {
            app.add_plugins(NetworkPlugin);
        }

        app.init_config::<NetherNetConfig>()
            .add_plugins((NetherServerPlugin, NetherHttpServerPlugin))
            .add_systems(Startup, bind)
            .add_systems(
                PreUpdate,
                (accept, mark_connected, receive, update_latency, wake_pump).chain().after(NetherServerSet).after(NetherHttpServerSet),
            )
            .add_systems(PostUpdate, send.after(NetworkSystems::Flush))
            .add_systems(Finish, renew_identity);
    }
}

fn wake_pump(mut scheduler: ResMut<Scheduler>) {
    scheduler.wake::<NetherNetTask>();
}

fn pump(_budget: In<Budget>, lan: Option<ResMut<NetherServer>>, http: Option<ResMut<NetherHttpServer>>) -> Wake {
    let lan = lan.and_then(|mut lan| {
        lan.update();
        lan.next_timeout()
    });
    let http = http.and_then(|mut http| {
        http.update();
        http.next_timeout()
    });
    lan.into_iter().chain(http).min().map_or(Wake::Done, Wake::after)
}

fn mark_connected(mut sessions: Query<&mut Session, Added<Session>>) {
    for mut session in &mut sessions {
        if matches!(session.id.transport, LAN | HTTP) {
            session.set_network_load(NetworkLoad::Low);
        }
    }
}

fn update_latency(lan: Option<Res<NetherServer>>, http: Option<Res<NetherHttpServer>>, mut sessions: Query<(&Session, &mut SessionLatency)>) {
    for (session, mut latency) in &mut sessions {
        let Some(id) = nether_id(&session.id) else { continue };
        let round_trip = match session.id.transport {
            LAN => lan.as_ref().and_then(|server| server.rtt(&id)),
            HTTP => http.as_ref().and_then(|server| server.rtt(&id)),
            _ => continue,
        };
        latency.set_if_neq(SessionLatency { round_trip });
    }
}

fn session_id(transport: &'static str, id: &NetherSessionId) -> SessionId {
    SessionId::new(transport, format!("{}/{}", id.network_id, id.connection_id), false)
}

fn nether_id(id: &SessionId) -> Option<NetherSessionId> {
    let (network_id, connection_id) = id.key.rsplit_once('/')?;
    Some(NetherSessionId {
        network_id: network_id.to_owned(),
        connection_id: connection_id.parse().ok()?,
    })
}

#[tracing::instrument(name = "network", skip_all)]
fn bind(server: Res<ServerConfig>, network: Res<NetworkConfig>, level: Res<LevelConfig>, nethernet: Res<NetherNetConfig>, mut commands: Commands) {
    let ip = IpAddr::V4(Ipv4Addr::from_str(network.ip.as_str()).unwrap_or_else(|err| {
        error!("{}: {}", err, network.ip);

        Ipv4Addr::UNSPECIFIED
    }));
    let bind_addr = SocketAddr::new(ip, network.port);
    let network_id = rand::random::<u64>();

    let mut data = ServerData::from(&motd(&server, network_id, bind_addr.port()));
    data.level_name = level.name.clone();

    let signaler = nethernet.signaler;
    if signaler.lan() {
        let lan_addr = SocketAddr::new(ip, LAN_DISCOVERY_PORT);
        let mut lan = NetherServer::new(network_id, lan_addr, |_| {}).expect("failed to bind nethernet lan signaler");
        lan.set_server_data(data.clone());
        info!("listening for nethernet lan connections on {lan_addr}");
        commands.insert_resource(lan);
    }
    if signaler.http() {
        let mut http = NetherHttpServer::bind_with(bind_addr, nethernet.media(bind_addr), |_| {}).expect("failed to bind nethernet http signaler");
        http.set_server_data(data);
        let store = IdentityStore::load_or_generate(IDENTITY_PATH).expect("failed to prepare nethernet identity");
        http.set_identity(store.identity().expect("nethernet identity was just validated"));
        commands.insert_resource(NetherIdentity(store));
        info!("listening for nethernet http signaling on {bind_addr}");
        if let Ok(media_addr) = http.media_addr() {
            match nethernet.public_ip {
                Some(public_ip) => info!("nethernet media on udp {media_addr}, advertised as {public_ip}"),
                None => info!("nethernet media on udp {media_addr}"),
            }
        }
        commands.insert_resource(http);
    }
}

#[derive(SystemParam)]
struct Accept<'w, 's> {
    server: Res<'w, ServerConfig>,
    network: Res<'w, NetworkConfig>,
    state: ResMut<'w, NetworkState>,
    commands: Commands<'w, 's>,
    sessions: Query<'w, 's, &'static mut Session>,
}

fn accept(mut lan_events: MessageReader<NetherServerEvent>, mut http_events: MessageReader<NetherHttpServerEvent>, accept: Accept) {
    let Accept {
        server,
        network,
        mut state,
        mut commands,
        mut sessions,
    } = accept;
    let options = |id: &SessionId| login_config(&server, &network, id);

    for event in lan_events.read() {
        match event {
            NetherServerEvent::SessionConnected(id) => state.connect(&mut commands, session_id(LAN, id), &options, &network.limits),
            NetherServerEvent::SessionDisconnected(id) => state.disconnect(&mut commands, &mut sessions, &session_id(LAN, id)),
        }
    }

    for event in http_events.read() {
        match event {
            NetherHttpServerEvent::SessionConnected(id) => state.connect(&mut commands, session_id(HTTP, id), &options, &network.limits),
            NetherHttpServerEvent::SessionDisconnected(id) => state.disconnect(&mut commands, &mut sessions, &session_id(HTTP, id)),
        }
    }
}

fn receive(
    lan: Option<ResMut<NetherServer>>,
    http: Option<ResMut<NetherHttpServer>>,
    network: Res<NetworkConfig>,
    state: Res<NetworkState>,
    bandwidth: Res<BandwidthTracker>,
    mut sessions: Query<&mut Session>,
    mut packets: MessageWriter<RawPacketReceived>,
) {
    let mut received: Vec<(SessionId, Box<[u8]>)> = Vec::new();
    if let Some(mut lan) = lan {
        while let Some((id, data)) = lan.recv() {
            received.push((session_id(LAN, &id), data));
        }
    }
    if let Some(mut http) = http {
        while let Some((id, data)) = http.recv() {
            received.push((session_id(HTTP, &id), data));
        }
    }

    let max_batch_size = network.max_batch_size;
    let now = std::time::Instant::now();
    for (id, data) in received {
        bandwidth.counters().add_received(data.len() as u64);

        let Some(entity) = state.entity(&id) else { continue };
        let Ok(mut session) = sessions.get_mut(entity) else { continue };

        for packet in session.receive(data.into_vec(), max_batch_size, now) {
            if packet.as_ref().meta().direction == Some(PacketDirection::ServerToClient) {
                continue;
            }
            packets.write(RawPacketReceived { entity, packet });
        }
    }
}

fn send(lan: Option<ResMut<NetherServer>>, http: Option<ResMut<NetherHttpServer>>, mut batches: MessageReader<SendBatchRequest>, mut disconnects: MessageReader<DisconnectRequest>) {
    let (mut lan, mut http) = (lan, http);

    for message in batches.read() {
        let Some(id) = nether_id(&message.id) else { continue };
        match message.id.transport {
            LAN => {
                if let Some(server) = lan.as_mut() {
                    let _ = server.send(&id, &message.batch.data);
                }
            }
            HTTP => {
                if let Some(server) = http.as_mut() {
                    let _ = server.send(&id, &message.batch.data);
                }
            }
            _ => {}
        }
    }

    for message in disconnects.read() {
        let Some(id) = nether_id(&message.id) else { continue };
        match message.id.transport {
            LAN => {
                if let Some(server) = lan.as_mut() {
                    server.disconnect(&id);
                }
            }
            HTTP => {
                if let Some(server) = http.as_mut() {
                    server.disconnect(&id);
                }
            }
            _ => {}
        }
    }
}

fn renew_identity(identity: Option<ResMut<NetherIdentity>>, http: Option<ResMut<NetherHttpServer>>) {
    let (Some(mut identity), Some(mut http)) = (identity, http) else { return };
    match identity.0.renew(IDENTITY_RENEWAL) {
        Some(Ok(renewed)) => http.set_identity(renewed),
        Some(Err(error)) => {
            let _tag = tracing::info_span!("network").entered();
            error!("failed to renew nethernet identity: {error}");
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chorus_core::config::Config;

    #[test]
    fn the_signaler_defaults_to_http_and_is_read_from_the_plugin_section() {
        assert_eq!(NetherNetConfig::default().signaler, Signaler::Http);
        let config = Config::from_table(
            toml::from_str(
                "[nethernet]
signaler = \"lan\"",
            )
            .unwrap(),
        );
        let section = config.get::<NetherNetConfig>();

        assert!(section.signaler.lan() && !section.signaler.http());
    }

    #[test]
    fn media_shares_the_signaling_port_unless_configured() {
        let signaling = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 19132));
        let media = NetherNetConfig::default().media(signaling);

        assert_eq!(media.media_addr, Some(signaling));
        assert_eq!(media.advertised_ip, None);
    }

    #[test]
    fn the_media_port_and_public_ip_are_read_from_the_plugin_section() {
        let config = Config::from_table(
            toml::from_str(
                "[nethernet]
media_port = 19133
public_ip = \"203.0.113.7\"",
            )
            .unwrap(),
        );
        let media = config.get::<NetherNetConfig>().media(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 19132)));

        assert_eq!(media.media_addr, Some(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 19133))));
        assert_eq!(media.advertised_ip, Some(IpAddr::from([203, 0, 113, 7])));
    }

    #[test]
    fn a_section_without_the_media_keys_still_loads() {
        let config = Config::from_table(
            toml::from_str(
                "[nethernet]
signaler = \"both\"",
            )
            .unwrap(),
        );
        let section = config.get::<NetherNetConfig>();

        assert_eq!((section.media_port, section.public_ip), (None, None));
        assert_eq!(
            toml::to_string(&section).unwrap(),
            "signaler = \"both\"
"
        );
    }
}
