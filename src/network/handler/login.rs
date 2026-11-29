use crate::network::handler::PacketReceivedMessage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::identity::PlayerIdentity;
use crate::vanilla::skin::PlayerAppearance;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, MessageWriter, Query};
use tracing::error;

pub fn handle_login(
    mut reader: MessageReader<PacketReceivedMessage>,
    mut writer: MessageWriter<SessionStateChangedMessage>,
    mut connection_writer: MessageWriter<PlayerConnectionMessage>,
    mut sessions: Query<&mut Session>,
    mut commands: Commands,
) {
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

            commands.entity(ev.entity).insert((
                PlayerIdentity::new(identity.display_name.clone(), identity.xuid.clone(), identity.identity.as_deref()),
                PlayerAppearance::from_client_data(&login.client_data),
            ));

            connection_writer.write(PlayerConnectionMessage::Login {
                entity: ev.entity,
                name: identity.display_name.clone(),
                xuid: identity.xuid.clone(),
            });

            session.set_state(SessionState::Resource, &mut writer);
        }
    }
}
