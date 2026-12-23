use crate::player::interaction::AttackRequest;
use crate::protocol::BedrockProtocol;
use crate::protocol::PacketReceived;
use bedrock::protocol::v662::enums::ItemUseOnActorInventoryTransactionType;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use glam::Vec3;

pub fn decode_attack_requests(mut reader: MessageReader<PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>, mut writer: MessageWriter<AttackRequest>) {
    for event in reader.read() {
        let packet = &event.packet;
        let InventoryTransactionData::ItemUseOnEntity(data) = &packet.data else {
            continue;
        };
        if data.action_type as u32 != ItemUseOnActorInventoryTransactionType::Attack as u32 {
            continue;
        }
        writer.write(AttackRequest {
            entity: event.entity,
            target_runtime_id: data.actor_runtime_id,
            click_position: Vec3::new(data.click_position.0, data.click_position.1, data.click_position.2),
            sequence: event.sequence,
        });
    }
}
