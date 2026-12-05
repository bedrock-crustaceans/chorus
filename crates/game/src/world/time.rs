use crate::level::world_state::WorldState;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::SetTimePacket;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::ResMut;

pub fn send_time(state: &WorldState, session: &mut Session) {
    session.send(BedrockProtocol::SetTimePacket(SetTimePacket { time: state.time as i32 }.into()));
}

pub fn advance_world_time(mut state: ResMut<WorldState>, mut sessions: Query<&mut Session>) {
    state.tick();
    if !state.is_time_sync_due() {
        return;
    }
    state.time_sync_pending = false;
    for mut session in &mut sessions {
        if session.get_state() == SessionState::Play {
            send_time(&state, &mut session);
        }
    }
}
