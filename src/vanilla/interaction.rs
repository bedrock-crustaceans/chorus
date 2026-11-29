use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::server_auth::interaction::AttackRequestMessage;
use bedrock::protocol::v662::enums::ItemUseOnActorInventoryTransactionType;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bevy_ecs::message::{MessageReader, MessageWriter};
use glam::Vec3;

pub fn decode_attack_requests(mut reader: MessageReader<PacketReceivedMessage>, mut writer: MessageWriter<AttackRequestMessage>) {
    for event in reader.read() {
        let BedrockProtocol::InventoryTransactionPacket(packet) = &event.packet else {
            continue;
        };
        let InventoryTransactionData::ItemUseOnEntity(data) = &packet.data else {
            continue;
        };
        if data.action_type as u32 != ItemUseOnActorInventoryTransactionType::Attack as u32 {
            continue;
        }
        writer.write(AttackRequestMessage {
            entity: event.entity,
            target_runtime_id: data.actor_runtime_id,
            click_position: Vec3::new(data.click_position.0, data.click_position.1, data.click_position.2),
        });
    }
}
