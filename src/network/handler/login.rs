use crate::network::handler::PacketReceivedMessage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::identity::PlayerIdentity;
use crate::vanilla::skin::PlayerAppearance;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Entity, MessageWriter, Query};
use tracing::{error, info};
use uuid::Uuid;

const LOGGED_IN_ELSEWHERE: &str = "disconnectionScreen.loggedinOtherLocation";

pub fn handle_login(
    mut reader: MessageReader<PacketReceivedMessage>,
    mut writer: MessageWriter<SessionStateChangedMessage>,
    mut connection_writer: MessageWriter<PlayerConnectionMessage>,
    mut sessions: Query<&mut Session>,
    online: Query<(Entity, &PlayerIdentity)>,
    mut commands: Commands,
) {
    let mut logged_in: Vec<(Entity, Uuid)> = online.iter().map(|(entity, identity)| (entity, identity.uuid())).collect();
    for ev in reader.read() {
        let Ok(mut session) = sessions.get_mut(ev.entity) else {
            error!("received PacketReceivedMessage from entity without a Session!");
            continue;
        };

        if session.get_state() != SessionState::Negotiating || session.is_closed() {
            continue;
        }

        let progress = match session.advance_login(ev.packet.clone()) {
            Ok(progress) => progress,
            Err(failure) => {
                session.fail_login(failure);
                continue;
            }
        };

        if progress.settings_accepted {
            connection_writer.write(PlayerConnectionMessage::PreLogin { entity: ev.entity });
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

            connection_writer.write(PlayerConnectionMessage::Login {
                entity: ev.entity,
                name: identity.display_name.clone(),
                xuid: identity.xuid.clone(),
            });
        }
    }
}
