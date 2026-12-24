use crate::actor::display::npc_dialogue_data;
use crate::dialogue::{CloseDialogueRequest, DialogueResponded, DialogueResponse, DialogueWindow, OpenDialogueRequest, PendingDialogue};
use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::{NpcDialogueActionType, NpcDialoguePacket};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::Query;

pub fn send_open_dialogues(
    mut reader: MessageReader<OpenDialogueRequest>,
    mut players: Query<(&mut PendingDialogue, &mut Session)>,
    npcs: Query<&ActorId>,
    mut responses: MessageWriter<DialogueResponded>,
) {
    for request in reader.read() {
        let Ok((mut pending, mut session)) = players.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        let Ok(npc_id) = npcs.get(request.npc) else {
            continue;
        };
        if let Some(replaced) = pending.take() {
            responses.write(replaced.respond(request.entity, DialogueResponse::Closed));
        }
        let (scene_name, action_json) = pending.open_with(request.npc, npc_id, &request.dialogue, request.context.clone(), request.responder);
        session.send(npc_dialogue_data(npc_id, &request.dialogue.body, &action_json));
        session.send(BedrockProtocol::NpcDialoguePacket(
            NpcDialoguePacket {
                npc_raw_id: npc_id.unique_id as u64,
                npc_dialogue_action_type: NpcDialogueActionType::Open,
                dialogue: request.dialogue.body.clone(),
                scene_name,
                npc_name: request.dialogue.title.clone(),
                action_json,
            }
            .into(),
        ));
    }
}

pub fn send_close_dialogues(mut reader: MessageReader<CloseDialogueRequest>, mut players: Query<(&mut PendingDialogue, &mut Session)>) {
    for request in reader.read() {
        let Ok((mut pending, mut session)) = players.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        let Some(window) = pending.close_window() else {
            continue;
        };
        session.send(close_packet(window));
    }
}

pub fn close_answered_dialogues(mut players: Query<(&mut PendingDialogue, &mut Session)>) {
    for (mut pending, mut session) in &mut players {
        if !pending.is_closing() || session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        if let Some(window) = pending.tick_closing() {
            session.send(close_packet(window));
        }
    }
}

fn close_packet(window: DialogueWindow) -> BedrockProtocol {
    BedrockProtocol::NpcDialoguePacket(
        NpcDialoguePacket {
            npc_raw_id: window.npc_unique_id as u64,
            npc_dialogue_action_type: NpcDialogueActionType::Close,
            dialogue: String::new(),
            scene_name: window.scene_name,
            npc_name: String::new(),
            action_json: String::new(),
        }
        .into(),
    )
}
