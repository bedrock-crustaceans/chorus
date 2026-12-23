use crate::bandwidth::BandwidthTracker;
use crate::login::auth::LoginAuthOIDC;
use crate::protocol::ProtoVersion;
use crate::protocol::routing::packet_router;
use crate::protocol::{BedrockProtocol, SupportedVersions};
use crate::session::state::{SessionState, SessionStateChanged};
use crate::session::{LoginConfig, Session, SessionLatency};
use crate::transport::{DisconnectRequest, SendBatchRequest, SessionId};
use bedrock::network::info::MINECRAFT_EDITION_MOTD;
use bedrock::network::motd::BedrockMOTD;
use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use chorus_core::config::{NetworkLimitsConfig, ServerConfig};
use chorus_core::schedule::Receive;
use std::collections::HashMap;
use tracing::{debug, info};

#[derive(Message)]
pub struct RawPacketReceived {
    pub entity: Entity,
    pub packet: BedrockProtocol,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetworkSystems {
    Route,
    Flush,
}

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(LoginAuthOIDC)
            .init_resource::<BandwidthTracker>()
            .init_resource::<NetworkState>()
            .init_resource::<SupportedVersions>()
            .add_message::<SendBatchRequest>()
            .add_message::<DisconnectRequest>()
            .add_message::<RawPacketReceived>()
            .add_message::<SessionStateChanged>()
            .add_systems(PreUpdate, enforce_timeouts);
    }

    fn finish(&self, app: &mut App) {
        let router = packet_router(app.world_mut());
        app.add_systems(Receive, router.in_set(NetworkSystems::Route));
    }
}

#[derive(Resource, Default)]
pub struct NetworkState {
    sessions: HashMap<SessionId, Entity>,
}

impl NetworkState {
    pub fn entity(&self, id: &SessionId) -> Option<Entity> {
        self.sessions.get(id).copied()
    }

    pub fn forget(&mut self, id: &SessionId) {
        self.sessions.remove(id);
    }

    #[tracing::instrument(name = "network", skip_all)]
    pub fn connect(&mut self, commands: &mut Commands, id: SessionId, options: &dyn Fn(&SessionId) -> LoginConfig, limits: &NetworkLimitsConfig) {
        let entity = commands.spawn_empty().id();
        let session = Session::new(entity, id.clone(), options(&id), limits);

        commands.entity(entity).insert((session, SessionLatency::default()));

        info!(transport = id.transport, key = %id.key, "connection opened");

        self.sessions.insert(id, entity);
    }

    pub fn disconnect(&mut self, commands: &mut Commands, sessions: &mut Query<&mut Session>, id: &SessionId) {
        let Some(entity) = self.sessions.remove(id) else { return };
        info!(transport = id.transport, key = %id.key, "connection closed");
        match sessions.get_mut(entity) {
            Ok(mut session) if session.get_state() == SessionState::Play => session.close(None),
            _ => commands.entity(entity).despawn(),
        }
    }
}

pub fn motd(server: &ServerConfig, guid: u64, port: u16) -> BedrockMOTD {
    BedrockMOTD {
        edition: MINECRAFT_EDITION_MOTD.to_owned(),
        name: server.name.clone(),
        sub_name: server.description.clone(),
        protocol: BedrockProtocol::PROTOCOL_VERSION,
        version: BedrockProtocol::GAME_VERSION.to_string(),
        player_count: 0,
        player_max: server.max_players,
        guid,
        game_mode: "Survival".to_string(),
        nintendo_limited: Some(false),
        port_v4: Some(port),
        port_v6: Some(port),
    }
}

fn enforce_timeouts(mut sessions: Query<&mut Session>) {
    let now = std::time::Instant::now();
    for mut session in &mut sessions {
        if session.is_closed() {
            continue;
        }
        if let Some(expiry) = session.expired(now) {
            debug!(transport = session.id.transport, key = %session.id.key, ?expiry, "closing expired session");
            session.close(Some(expiry.reason()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::login_config;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_core::config::{NetworkConfig, ServerConfig};

    #[test]
    fn a_connect_and_disconnect_in_one_frame_leaves_no_session() {
        let mut world = World::new();
        world.init_resource::<NetworkState>();
        let (server, network) = (ServerConfig::default(), NetworkConfig::default());
        world
            .run_system_once(move |mut state: ResMut<NetworkState>, mut sessions: Query<&mut Session>, mut commands: Commands| {
                let id = SessionId::new("test", "7", false);
                let options = |id: &SessionId| login_config(&server, &network, id);
                state.connect(&mut commands, id.clone(), &options, &network.limits);
                state.disconnect(&mut commands, &mut sessions, &id);
            })
            .unwrap();
        assert_eq!(world.query::<&Session>().iter(&world).count(), 0);
        assert!(state_is_empty(&world));
    }

    fn state_is_empty(world: &World) -> bool {
        world.resource::<NetworkState>().sessions.is_empty()
    }
}
