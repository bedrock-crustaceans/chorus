use crate::network::handler::RawPacketReceived;
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::device::PlayerDevice;
use crate::player::identity::PlayerIdentity;
use crate::player::skin::PlayerAppearance;
use crate::protocol::SupportedVersions;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Entity, MessageWriter, Query, Res, ResMut};
use chorus_network::login::auth::AuthKeys;
use tracing::{error, info};
use uuid::Uuid;

const LOGGED_IN_ELSEWHERE: &str = "disconnectionScreen.loggedinOtherLocation";

pub fn handle_login(
    mut reader: MessageReader<RawPacketReceived>,
    mut writer: MessageWriter<SessionStateChanged>,
    mut connection_writer: MessageWriter<PlayerConnectionChanged>,
    mut sessions: Query<(Entity, &mut Session)>,
    supported: Res<SupportedVersions>,
    mut keys: ResMut<AuthKeys>,
    online: Query<(Entity, &PlayerIdentity)>,
    mut commands: Commands,
) {
    let mut attempts = Vec::new();
    for ev in reader.read() {
        let Ok((_, mut session)) = sessions.get_mut(ev.entity) else {
            error!("received RawPacketReceived from entity without a Session!");
            continue;
        };

        if session.get_state() != SessionState::Negotiating || session.is_closed() {
            continue;
        }

        match session.advance_login(ev.packet.clone(), &supported, &mut keys) {
            Ok(progress) => attempts.push((ev.entity, progress)),
            Err(failure) => session.fail_login(failure),
        }
    }
    for (entity, mut session) in &mut sessions {
        if session.is_closed() {
            continue;
        }
        match session.resume_login(&mut keys) {
            Some(Ok(progress)) => attempts.push((entity, progress)),
            Some(Err(failure)) => session.fail_login(failure),
            None => {}
        }
    }

    let mut logged_in: Vec<(Entity, Uuid)> = online.iter().map(|(entity, identity)| (entity, identity.uuid())).collect();
    for (entity, progress) in attempts {
        if progress.settings_accepted {
            connection_writer.write(PlayerConnectionChanged::PreLogin { entity });
        }

        let Some(login) = progress.completed else { continue };
        let Ok((_, mut session)) = sessions.get_mut(entity) else { continue };
        if session.is_closed() {
            continue;
        }

        let identity = login.authentication.identity();
        let player = PlayerIdentity::new(identity.display_name.clone(), identity.xuid.clone(), identity.identity.as_deref());
        let uuid = player.uuid();

        let appearance = PlayerAppearance::from_client_data(&identity.display_name, &login.client_data);
        commands.entity(entity).insert((player, appearance, PlayerDevice::from_client_data(&login.client_data)));
        session.set_state(SessionState::Resource, &mut writer);

        let earlier: Vec<Entity> = logged_in.iter().filter(|(other, id)| *id == uuid && *other != entity).map(|(other, _)| *other).collect();
        logged_in.retain(|(_, id)| *id != uuid);
        logged_in.push((entity, uuid));
        for earlier in earlier {
            if let Ok((_, mut earlier)) = sessions.get_mut(earlier) {
                info!("{} logged in again, closing the earlier session", identity.display_name);
                earlier.close(Some(LOGGED_IN_ELSEWHERE));
            }
        }

        connection_writer.write(PlayerConnectionChanged::Login {
            entity,
            name: identity.display_name.clone(),
            xuid: identity.xuid.clone(),
        });
    }
}
