use crate::level::world_state::WorldState;
use crate::level::{DimensionId, LevelOf};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::SetTimePacket;
use bevy_ecs::prelude::{Entity, Query};

pub fn send_time(state: &WorldState, session: &mut Session) {
    session.send(BedrockProtocol::SetTimePacket(SetTimePacket { time: state.time as i32 }.into()));
}

pub fn advance_world_time(mut levels: Query<(Entity, &mut WorldState)>, level_of: LevelOf, mut sessions: Query<(&mut Session, &DimensionId)>) {
    let mut due = Vec::new();
    for (level, mut state) in &mut levels {
        state.tick();
        if state.is_time_sync_due() {
            state.time_sync_pending = false;
            due.push((level, *state));
        }
    }
    if due.is_empty() {
        return;
    }
    for (mut session, dimension) in &mut sessions {
        if session.get_state() != SessionState::Play {
            continue;
        }
        if let Some((_, state)) = level_of.get(*dimension).and_then(|level| due.iter().find(|(due, _)| *due == level)) {
            send_time(state, &mut session);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::test_levels::{FIRST, SECOND, play_session, two_levels};
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn every_level_keeps_its_own_time() {
        let (mut world, first, second) = two_levels();
        world.get_mut::<WorldState>(second).unwrap().daylight_cycle = false;
        for _ in 0..5 {
            world.run_system_once(advance_world_time).unwrap();
        }
        assert_eq!(world.get::<WorldState>(first).unwrap().time, 5);
        assert_eq!(world.get::<WorldState>(second).unwrap().time, 0);
        assert_eq!(world.get::<WorldState>(second).unwrap().world_ticks, 5);
    }

    #[test]
    fn a_time_sync_reaches_only_the_players_in_that_level() {
        let (mut world, _, second) = two_levels();
        let in_first = play_session(&mut world, FIRST);
        let in_second = play_session(&mut world, SECOND);
        world.get_mut::<WorldState>(second).unwrap().set_time(1000);
        world.run_system_once(advance_world_time).unwrap();
        let sent = |world: &mut bevy_ecs::world::World, player| world.get::<Session>(player).unwrap().queued().len();
        assert_eq!(sent(&mut world, in_first), 0);
        assert_eq!(sent(&mut world, in_second), 1);
    }
}
