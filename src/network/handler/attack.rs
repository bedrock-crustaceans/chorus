use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::Entity;

const ATTACK: i32 = 1;

#[derive(Message, Clone, Copy, Debug)]
pub struct AttackMessage {
    pub entity: Entity,
    pub target_runtime_id: u64,
}

pub fn decode_attacks(mut packet_reader: MessageReader<PacketReceivedMessage>, mut writer: MessageWriter<AttackMessage>) {
    for ev in packet_reader.read() {
        if let BedrockProtocol::InventoryTransactionPacket(packet) = &ev.packet
            && let InventoryTransactionData::ItemUseOnEntity(data) = &packet.data
            && data.action_type == ATTACK
        {
            writer.write(AttackMessage {
                entity: ev.entity,
                target_runtime_id: data.actor_runtime_id,
            });
        }
    }
}
