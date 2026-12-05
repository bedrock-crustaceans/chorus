use crate::network::handler::RawPacketReceived;
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::identity::PlayerIdentity;
use crate::player::skin::PlayerAppearance;
use crate::protocol::SupportedVersions;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Entity, MessageWriter, Query, Res};
use tracing::{error, info};
use uuid::Uuid;

const LOGGED_IN_ELSEWHERE: &str = "disconnectionScreen.loggedinOtherLocation";

pub fn handle_login(
    mut reader: MessageReader<RawPacketReceived>,
    mut writer: MessageWriter<SessionStateChanged>,
    mut connection_writer: MessageWriter<PlayerConnectionChanged>,
    mut sessions: Query<&mut Session>,
    supported: Res<SupportedVersions>,
    online: Query<(Entity, &PlayerIdentity)>,
    mut commands: Commands,
) {
    let mut logged_in: Vec<(Entity, Uuid)> = online.iter().map(|(entity, identity)| (entity, identity.uuid())).collect();
    for ev in reader.read() {
        let Ok(mut session) = sessions.get_mut(ev.entity) else {
            error!("received RawPacketReceived from entity without a Session!");
            continue;
        };

        if session.get_state() != SessionState::Negotiating || session.is_closed() {
            continue;
        }

        let progress = match session.advance_login(ev.packet.clone(), &supported) {
            Ok(progress) => progress,
            Err(failure) => {
                session.fail_login(failure);
                continue;
            }
        };

        if progress.settings_accepted {
            connection_writer.write(PlayerConnectionChanged::PreLogin { entity: ev.entity });
        }

        if let Some(login) = progress.completed {
            let identity = login.authentication.identity();
            let player = PlayerIdentity::new(identity.display_name.clone(), identity.xuid.clone(), identity.identity.as_deref());
            let uuid = player.uuid();

            commands.entity(ev.entity).insert((player, PlayerAppearance::from_client_data(&login.client_data)));
            session.set_state(SessionState::Resource, &mut writer);

            let earlier: Vec<Entity> = logged_in.iter().filter(|(entity, other)| *other == uuid && *entity != ev.entity).map(|(entity, _)| *entity).collect();
            logged_in.retain(|(_, other)| *other != uuid);
            logged_in.push((ev.entity, uuid));
            for entity in earlier {
                if let Ok(mut earlier) = sessions.get_mut(entity) {
                    info!("{} logged in again, closing the earlier session", identity.display_name);
                    earlier.close(Some(LOGGED_IN_ELSEWHERE));
                }
            }

            connection_writer.write(PlayerConnectionChanged::Login {
                entity: ev.entity,
                name: identity.display_name.clone(),
                xuid: identity.xuid.clone(),
            });
        }
    }
}
