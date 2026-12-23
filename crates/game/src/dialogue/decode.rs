use crate::dialogue::{DialogueResponded, DialogueResponse, PendingDialogue};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::{BedrockProtocol, PacketReceived};
use bedrock::protocol::v662::packets::{NpcRequestPacket, RequestType};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::Query;

pub fn decode_npc_requests(
    mut reader: MessageReader<PacketReceived<NpcRequestPacket<BedrockProtocol>>>,
    mut players: Query<(&Session, &mut PendingDialogue)>,
    mut responses: MessageWriter<DialogueResponded>,
) {
    for ev in reader.read() {
        let Ok((session, mut pending)) = players.get_mut(ev.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        let runtime_id = ev.packet.npc_runtime_id.0;
        let scene_name = ev.packet.scene_name.as_str();
        match ev.packet.request_type {
            RequestType::ExecuteAction => {
                let Ok(index) = usize::try_from(ev.packet.action_index) else {
                    continue;
                };
                let valid = pending
                    .active()
                    .is_some_and(|active| active.npc_runtime_id == runtime_id && active.scene_name == scene_name && index < active.button_count);
                if !valid {
                    continue;
                }
                let Some(active) = pending.take() else {
                    continue;
                };
                responses.write(DialogueResponded {
                    entity: ev.entity,
                    npc: active.npc,
                    response: DialogueResponse::Button(index),
                    context: active.context,
                    responder: active.responder,
                });
            }
            RequestType::ExecuteClosingCommands => {
                let Some(active) = pending.take_matching(runtime_id, scene_name) else {
                    continue;
                };
                responses.write(DialogueResponded {
                    entity: ev.entity,
                    npc: active.npc,
                    response: DialogueResponse::Closed,
                    context: active.context,
                    responder: active.responder,
                });
            }
            RequestType::ExecuteOpeningCommands | RequestType::SetActions | RequestType::SetName | RequestType::SetSkin | RequestType::SetInteractText => {}
        }
    }
}
