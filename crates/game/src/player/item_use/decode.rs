use crate::inventory::PlayerInventory;
use crate::player::item_use::using::ItemInUse;
use crate::player::item_use::{ItemUseKind, ItemUseRequest, ItemUsed, ItemUsedOnBlock};
use crate::protocol::{BedrockProtocol, PacketReceived, write_in_arrival_order};
use crate::server::ServerState;
use bedrock::protocol::v662::enums::ItemUseInventoryTransactionType;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bedrock::protocol::v2259::enums::PlayerAuthInputData;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res};
use glam::{IVec3, Vec3};

const CLICK_AIR: i32 = 1;
const RELEASE: i32 = 0;
fn transaction_kind(packet: &InventoryTransactionPacket<BedrockProtocol>) -> Option<ItemUseKind> {
    match &packet.data {
        InventoryTransactionData::ItemUse(data) if data.action_type == CLICK_AIR => Some(ItemUseKind::Start),
        InventoryTransactionData::ItemRelease(data) if data.action_type == RELEASE => Some(ItemUseKind::Release),
        _ => None,
    }
}

fn input_kind(packet: &PlayerAuthInputPacket<BedrockProtocol>) -> Option<ItemUseKind> {
    let flagged = packet.input_data.contains(&PlayerAuthInputData::StartUsingItem);
    let clicked = packet.item_use_transaction.as_ref().is_some_and(|transaction| transaction.item_use.action_type == CLICK_AIR);
    (flagged || clicked).then_some(ItemUseKind::Start)
}

fn block_use(is_place: bool, position: (i32, i32, i32), face: i32, click: (f32, f32, f32), slot: i32) -> Option<(IVec3, i32, Vec3, u8)> {
    is_place.then(|| {
        (
            IVec3::new(position.0, position.1, position.2),
            face,
            Vec3::new(click.0, click.1, click.2),
            u8::try_from(slot).unwrap_or_default(),
        )
    })
}

macro_rules! block_use_of {
    ($data:expr) => {{
        let data = $data;
        block_use(
            data.action_type as u32 == ItemUseInventoryTransactionType::Place as u32,
            (data.block_position.x, data.block_position.y, data.block_position.z),
            data.block_face as i32,
            data.click_position,
            data.hotbar_slot as i32,
        )
    }};
}

pub fn decode_item_use_on_block(
    mut transactions: MessageReader<PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>,
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    players: Query<&PlayerInventory>,
    mut writer: MessageWriter<ItemUsedOnBlock>,
) {
    let from_transactions = transactions.read().map(|ev| {
        let used = match &ev.packet.data {
            InventoryTransactionData::ItemUse(data) => block_use_of!(data),
            _ => None,
        };
        (ev.sequence, (ev.entity, used))
    });
    let from_inputs = inputs.read().map(|ev| {
        (
            ev.sequence,
            (ev.entity, ev.packet.item_use_transaction.as_ref().and_then(|transaction| block_use_of!(&transaction.item_use))),
        )
    });
    let decoded = from_transactions
        .chain(from_inputs)
        .filter_map(|(sequence, (entity, used))| {
            let (Some((position, face, click, slot)), Ok(inventory)) = (used, players.get(entity)) else {
                return None;
            };
            Some((
                sequence,
                ItemUsedOnBlock {
                    entity,
                    item: inventory.main().get(usize::from(slot)).map_or(0, |held| held.id),
                    slot,
                    position,
                    face,
                    click,
                    sequence,
                },
            ))
        })
        .collect();
    write_in_arrival_order(&mut writer, decoded);
}

pub fn decode_item_use(
    mut transactions: MessageReader<PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>,
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    players: Query<(&PlayerInventory, &ItemInUse)>,
    server: Res<ServerState>,
    mut writer: MessageWriter<ItemUseRequest>,
) {
    let now = server.tick();
    let kinds = transactions
        .read()
        .map(|ev| (ev.sequence, (ev.entity, transaction_kind(&ev.packet))))
        .chain(inputs.read().map(|ev| (ev.sequence, (ev.entity, input_kind(&ev.packet)))));
    let decoded = kinds
        .filter_map(|(sequence, (entity, kind))| {
            let kind = kind?;
            let (inventory, using) = players.get(entity).ok()?;
            let (item, slot) = (inventory.held_item().id, inventory.held_slot());
            let message = match kind {
                ItemUseKind::Start => ItemUsed::start(entity, item, slot),
                ItemUseKind::Release => ItemUsed::release(entity, item, slot, using.held_ticks(item, slot, now)),
            };
            Some((sequence, ItemUseRequest(message)))
        })
        .collect();
    write_in_arrival_order(&mut writer, decoded);
}
