use crate::actor::net::flags_packet;
use crate::entity::components::actor_id::ActorId;
use crate::level::level::Level;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::gamemode::Gamemode;
use crate::player::spawn::SpawnPointChanged;
use crate::world::announce::player_spawn_changed;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, Res};

pub fn send_spawn_point_changes(mut reader: MessageReader<SpawnPointChanged>, level: Res<Level>, mut sessions: Query<&mut Session>) {
    for change in reader.read() {
        if let Ok(mut session) = sessions.get_mut(change.entity) {
            session.send(player_spawn_changed(&level, change.position, change.dimension));
        }
    }
}

pub fn send_sleep_state(mut reader: MessageReader<crate::world::bed::SleepStateChanged>, mut players: Query<(&mut Session, &ActorId, &Gamemode, &PlayerFlags)>) {
    for change in reader.read() {
        let Ok((mut session, actor, gamemode, flags)) = players.get_mut(change.entity) else {
            continue;
        };
        if session.get_state() == SessionState::Play {
            session.send(flags_packet(actor, gamemode, flags));
        }
    }
}
