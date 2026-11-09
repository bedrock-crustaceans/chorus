use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v2168::enums::PlayerAuthInputData;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::Entity;

const CLICK_AIR: i32 = 1;
const RELEASE: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseKind {
    Start,
    Release,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUseMessage {
    pub entity: Entity,
    pub kind: ItemUseKind,
}

pub fn decode_item_use(mut packet_reader: MessageReader<PacketReceivedMessage>, mut writer: MessageWriter<ItemUseMessage>) {
    for ev in packet_reader.read() {
        let kind = match &ev.packet {
            BedrockProtocol::InventoryTransactionPacket(packet) => match &packet.data {
                InventoryTransactionData::ItemUse(data) if data.action_type == CLICK_AIR => Some(ItemUseKind::Start),
                InventoryTransactionData::ItemRelease(data) if data.action_type == RELEASE => Some(ItemUseKind::Release),
                _ => None,
            },
            BedrockProtocol::PlayerAuthInputPacket(packet) => {
                let flagged = packet.input_data.contains(&PlayerAuthInputData::StartUsingItem);
                let clicked = packet.item_use_transaction.as_ref().is_some_and(|transaction| transaction.item_use.action_type == CLICK_AIR);
                (flagged || clicked).then_some(ItemUseKind::Start)
            }
            _ => None,
        };

        if let Some(kind) = kind {
            writer.write(ItemUseMessage { entity: ev.entity, kind });
        }
    }
}
