use crate::actor::viewers::Hidden;
use crate::core::config::{AppConfigExt, ConfigSection, LevelConfig, NetworkConfig, ServerConfig};
use crate::network::session::{Session, state::SessionState};
use crate::player::identity::PlayerIdentity;
use crate::protocol::{BedrockProtocol, ProtoVersion};
use bevy_app::{App, Plugin, PostStartup, PostUpdate};
use bevy_ecs::prelude::*;
use chorus_server::console::strip_formatting;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};
use tracing::{error, info};

const MAX_REPLY: usize = 1400;
const ROTATION: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests;

pub struct QueryPlugin;

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct QueryConfig {
    pub enabled: bool,
    pub port: u16,
}

impl Default for QueryConfig {
    fn default() -> Self {
        Self { enabled: false, port: 19133 }
    }
}

impl ConfigSection for QueryConfig {
    const NAME: &'static str = "query";
}

impl Plugin for QueryPlugin {
    fn build(&self, app: &mut App) {
        app.init_config::<QueryConfig>();
        if app.world().resource::<QueryConfig>().enabled {
            app.add_systems(PostStartup, bind).add_systems(PostUpdate, poll.run_if(resource_exists::<Listener>));
        }
    }
}

#[derive(Resource)]
struct Listener {
    socket: UdpSocket,
    challenges: Challenges,
}

fn bind(mut commands: Commands, network: Res<NetworkConfig>, config: Res<QueryConfig>) {
    let Ok(ip) = network.ip.parse::<Ipv4Addr>() else {
        error!("invalid query bind IP: {}", network.ip);
        return;
    };
    let addr = SocketAddr::from((ip, config.port));
    match UdpSocket::bind(addr).and_then(|socket| {
        socket.set_nonblocking(true)?;
        Ok(socket)
    }) {
        Ok(socket) => {
            info!("listening for GameSpy4 queries on {addr}");
            commands.insert_resource(Listener {
                socket,
                challenges: Challenges::new(Instant::now()),
            });
        }
        Err(err) => error!("failed to start GameSpy4 query on {addr}: {err}"),
    }
}

struct Challenges {
    current: [u8; 32],
    previous: Option<[u8; 32]>,
    since: Instant,
}

impl Challenges {
    fn new(now: Instant) -> Self {
        Self {
            current: rand::random(),
            previous: None,
            since: now,
        }
    }

    fn rotate(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.since);
        if elapsed >= ROTATION {
            self.previous = (elapsed < ROTATION * 2).then_some(self.current);
            self.current = rand::random();
            self.since = now;
        }
    }

    fn token(secret: &[u8; 32], addr: SocketAddr) -> i32 {
        let digest = Sha256::new()
            .chain_update(secret)
            .chain_update(match addr.ip() {
                std::net::IpAddr::V4(ip) => ip.to_ipv6_mapped().octets(),
                std::net::IpAddr::V6(ip) => ip.octets(),
            })
            .chain_update(addr.port().to_be_bytes())
            .finalize();
        i32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) & i32::MAX
    }

    fn reply(&self, addr: SocketAddr, packet: &[u8], stats: impl FnOnce(bool) -> Vec<u8>) -> Option<Vec<u8>> {
        let [0xfe, 0xfd, kind, a, b, c, d, ref payload @ ..] = *packet else { return None };
        let mut reply = vec![kind, a, b, c, d];
        match (kind, payload) {
            (9, []) => field(&mut reply, &Self::token(&self.current, addr).to_string()),
            // the padding of a full stat request differs between clients, only its length matters
            (0, token) if matches!(token.len(), 4 | 8) => {
                if !std::iter::once(&self.current).chain(&self.previous).any(|key| Self::token(key, addr).to_be_bytes() == token[..4]) {
                    return None;
                }
                reply.extend(stats(token.len() == 8));
            }
            _ => return None,
        }
        Some(reply)
    }
}

fn poll(mut listener: ResMut<Listener>, server: Res<ServerConfig>, network: Res<NetworkConfig>, level: Res<LevelConfig>, players: Query<(&Session, &PlayerIdentity), Without<Hidden>>) {
    let mut cache = [None, None];
    listener.receive(|full| {
        cache[usize::from(full)]
            .get_or_insert_with(|| {
                let names = players
                    .iter()
                    .filter(|(session, _)| session.get_state() == SessionState::Play && !session.is_closed())
                    .map(|(_, identity)| identity.name());
                stats(full, &server, &network, &level.name, names)
            })
            .clone()
    });
}

impl Listener {
    fn receive(&mut self, mut stats: impl FnMut(bool) -> Vec<u8>) {
        self.challenges.rotate(Instant::now());
        let mut buf = [0; 16];
        for _ in 0..32 {
            let (len, addr) = match self.socket.recv_from(&mut buf) {
                Ok(received) => received,
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                // Windows reports oversized datagrams and unreachable peers as errors
                Err(_) => continue,
            };
            if let Some(reply) = self.challenges.reply(addr, &buf[..len], &mut stats) {
                let _ = self.socket.send_to(&reply, addr);
            }
        }
    }
}

fn field(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(value.as_bytes());
    out.push(0);
}

fn clean(value: &str) -> String {
    let value = strip_formatting(value);
    value[..value.floor_char_boundary(128)].replace('\0', "")
}

fn stats<'a>(full: bool, server: &ServerConfig, network: &NetworkConfig, map: &str, names: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut players = Vec::new();
    let count = names
        .inspect(|name| {
            if full && players.len() < MAX_REPLY {
                let name = clean(name);
                if !name.is_empty() {
                    field(&mut players, &name);
                }
            }
        })
        .count()
        .to_string();
    let mut out = Vec::new();
    let hostname = clean(&server.name);
    let map = clean(map);
    let max = server.max_players.to_string();
    if !full {
        for value in [&*hostname, "SMP", &map, &count, &max] {
            field(&mut out, value);
        }
        // GameSpy4 uses little endian for the game port only.
        out.extend(network.port.to_le_bytes());
        field(&mut out, &network.ip);
        return out;
    }
    out.extend(b"splitnum\0\x80\0");
    for (key, value) in [
        ("hostname", hostname.as_str()),
        ("gametype", "SMP"),
        ("game_id", "MINECRAFTPE"),
        ("version", BedrockProtocol::GAME_VERSION),
        ("plugins", concat!("Chorus ", env!("CARGO_PKG_VERSION"))),
        ("map", &map),
        ("numplayers", &count),
        ("maxplayers", &max),
        ("whitelist", "off"),
        ("hostip", &network.ip),
        ("hostport", &network.port.to_string()),
    ] {
        field(&mut out, key);
        field(&mut out, value);
    }
    out.extend(b"\0\x01player_\0\0");
    let limit = (MAX_REPLY - 6 - out.len()).min(players.len());
    if let Some(end) = players[..limit].iter().rposition(|&byte| byte == 0) {
        out.extend(&players[..=end]);
    }
    out.push(0);
    out
}
