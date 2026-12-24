use crate::actor::physics::collision_volumes_of;
use crate::block::BlockId;
use crate::block_edit::{BlockAction, BlockActionKind, BlockActionRequest};
use crate::block_edit::{BlockEditRejected, BlockEffect, BlockEffectRequest, LAYERS};
use crate::inventory::PlayerInventory;
use crate::inventory::net::send_held_item;
use crate::inventory::window::sync::block_actor_data_packet;
use crate::level::DimensionId;
use crate::level::block_entity::{BlockEntityAt, ClientNbt};
use crate::level::{BlockUpdated, DimensionAccess, Dimensions, LevelEventRequest, LevelSoundRequest};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::{BedrockProtocol, PacketReceived, write_in_arrival_order};
use crate::registry::block_registry::BlockRegistry;
use bedrock::protocol::v662::enums::ItemUseInventoryTransactionType;
use bedrock::protocol::v662::enums::PlayerActionType as BlockActionType;
use bedrock::protocol::v662::packets::LevelEventPacket;
use bedrock::protocol::v662::packets::UpdateBlockPacket;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v766::enums::LevelEvent;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v1001::packets::LevelSoundEventPacket;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bedrock::protocol::v2193::types::ItemUseTransactionData;
use bedrock::protocol::v2259::enums::PlayerActionType;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use glam::{IVec3, Vec3};
use std::collections::HashSet;
use tracing::debug;

macro_rules! action_mapper {
    ($name:ident, $kind:ty) => {
        fn $name(action: &$kind) -> Option<BlockAction> {
            match action {
                <$kind>::CrackBlock => Some(BlockAction::Crack),
                <$kind>::StartDestroyBlock => Some(BlockAction::StartBreak),
                <$kind>::ContinueDestroyBlock => Some(BlockAction::ContinueBreak),
                <$kind>::AbortDestroyBlock => Some(BlockAction::AbortBreak),
                <$kind>::StopDestroyBlock => Some(BlockAction::StopBreak),
                <$kind>::PredictDestroyBlock | <$kind>::CreativeDestroyBlock => Some(BlockAction::FinishBreak),
                _ => None,
            }
        }
    };
}

action_mapper!(map_action, PlayerActionType);
action_mapper!(map_block_action, BlockActionType);

fn place_request(entity: Entity, sequence: u64, data: &ItemUseTransactionData<BedrockProtocol>) -> BlockActionRequest {
    BlockActionRequest {
        entity,
        action: BlockAction::Place,
        position: IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
        face: data.block_face as i32,
        slot: u8::try_from(data.hotbar_slot).ok(),
        predicted: data.client_prediction == 1,
        click_position: Vec3::new(data.click_position.0, data.click_position.1, data.click_position.2),
        target_block: Some(BlockId(data.block_runtime_id as i32)),
        sequence,
    }
}

pub fn decode_block_actions(
    mut actions: MessageReader<PacketReceived<PlayerActionPacket<BedrockProtocol>>>,
    mut transactions: MessageReader<PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>,
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    mut action_writer: MessageWriter<BlockActionRequest>,
) {
    let mut decoded = Vec::new();
    for ev in actions.read() {
        if let Some(action) = map_action(&ev.packet.action) {
            let position = &ev.packet.block_position;
            decoded.push((
                ev.sequence,
                BlockActionRequest {
                    entity: ev.entity,
                    action,
                    position: IVec3::new(position.x, position.y, position.z),
                    face: ev.packet.face,
                    slot: None,
                    predicted: true,
                    click_position: Vec3::ZERO,
                    target_block: None,
                    sequence: ev.sequence,
                },
            ));
        }
    }
    for ev in transactions.read() {
        if let InventoryTransactionData::ItemUse(data) = &ev.packet.data
            && data.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
        {
            decoded.push((ev.sequence, place_request(ev.entity, ev.sequence, data)));
        }
    }
    for ev in inputs.read() {
        let packet = &ev.packet;
        if let Some(transaction) = &packet.item_use_transaction
            && transaction.item_use.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
        {
            let data = &transaction.item_use;
            decoded.push((ev.sequence, place_request(ev.entity, ev.sequence, data)));
        }
        for (action, kind) in packet
            .player_block_actions
            .iter()
            .flatten()
            .filter_map(|action| map_block_action(&action.action_type).map(|kind| (action, kind)))
        {
            decoded.push((
                ev.sequence,
                BlockActionRequest {
                    entity: ev.entity,
                    action: kind,
                    position: IVec3::new(action.position.x, action.position.y, action.position.z),
                    face: action.facing,
                    slot: None,
                    predicted: true,
                    click_position: Vec3::ZERO,
                    target_block: None,
                    sequence: ev.sequence,
                },
            ));
        }
    }
    write_in_arrival_order(&mut action_writer, decoded);
}

pub fn broadcast_level_events(mut reader: MessageReader<LevelEventRequest>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != msg.dimension {
                continue;
            }

            session.send(BedrockProtocol::LevelEventPacket(
                LevelEventPacket {
                    event_id: msg.event_id,
                    position: (msg.position.x, msg.position.y, msg.position.z),
                    data: msg.data,
                }
                .into(),
            ));
        }
    }
}

pub fn broadcast_level_sounds(mut reader: MessageReader<LevelSoundRequest>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != msg.dimension {
                continue;
            }

            session.send(BedrockProtocol::LevelSoundEventPacket(
                LevelSoundEventPacket {
                    event_name: msg.name.to_string(),
                    position: (msg.position.x, msg.position.y, msg.position.z),
                    data: msg.data,
                    actor_identifier: msg.source.as_ref().map_or(":", |source| source.identifier.as_str()).to_string(),
                    is_baby_mob: false,
                    is_global: false,
                    entity_unique_id: msg.source.as_ref().map_or(u64::MAX, |source| source.unique_id as u64),
                    fire_at_position: None,
                }
                .into(),
            ));
        }
    }
}

const RESYNC_FLAGS: u32 = 3;
const BROADCAST_FLAGS: u32 = 0xB;

pub fn resync_cells(rejection: &BlockEditRejected) -> Vec<IVec3> {
    let mut cells = Vec::with_capacity(10);
    let mut add = |cell: IVec3| {
        if !cells.contains(&cell) {
            cells.push(cell);
        }
    };
    for anchor in [rejection.target, rejection.position] {
        for offset in [IVec3::ZERO, IVec3::Y, IVec3::NEG_Y] {
            add(anchor + offset);
        }
    }
    if rejection.kind == BlockActionKind::Place {
        for offset in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            add(rejection.target + offset);
        }
    }
    cells
}

/// Breaking a block only changes the client's view of a neighbour that can be its other half or stand on it.
/// Air and full blocks are neither.
fn may_follow_a_break(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, cell: IVec3) -> bool {
    let air = registry.air();
    level.get_block(dimension, cell.into(), 0).is_some_and(|block| {
        let mut full = false;
        collision_volumes_of(registry, block, Some(air), IVec3::ZERO, &mut |min, max| {
            full |= min.cmple(Vec3::ZERO).all() && max.cmpge(Vec3::ONE).all();
        });
        block != air && !full
    })
}

fn cells_to_resend(rejection: &BlockEditRejected, level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId) -> Vec<IVec3> {
    let mut cells = resync_cells(rejection);
    if rejection.kind == BlockActionKind::Break {
        cells.retain(|cell| *cell == rejection.target || *cell == rejection.position || may_follow_a_break(level, registry, dimension, *cell));
    }
    cells
}

pub fn authoritative_blocks(level: &dyn DimensionAccess, dimension: DimensionId, cells: &[IVec3]) -> Vec<BlockUpdated> {
    cells
        .iter()
        .flat_map(|cell| {
            (0..LAYERS).filter_map(move |layer| {
                let block_id = level.get_block(dimension, (*cell).into(), layer)?;
                Some(BlockUpdated {
                    dimension,
                    pos: (*cell).into(),
                    layer,
                    block: block_id,
                })
            })
        })
        .collect()
}

fn update_block_packet(message: &BlockUpdated, flags: u32) -> BedrockProtocol {
    BedrockProtocol::UpdateBlockPacket(
        UpdateBlockPacket {
            block_position: NetworkBlockPosition {
                x: message.pos.x,
                y: message.pos.y,
                z: message.pos.z,
            },
            block_runtime_id: message.block.raw() as u32,
            flags,
            layer: message.layer as u32,
        }
        .into(),
    )
}

pub fn resync_rejected_edits(
    mut reader: MessageReader<BlockEditRejected>,
    level: Dimensions,
    registry: Res<BlockRegistry>,
    block_entities: (BlockEntityAt, Query<&ClientNbt>),
    mut players: Query<(&mut Session, &ChunkView, &PlayerInventory)>,
) {
    let (at, client) = block_entities;
    let mut held_resynced = Vec::new();
    let mut resent = HashSet::new();
    for rejection in reader.read().filter(|rejection| rejection.predicted) {
        let Ok((mut session, view, inventory)) = players.get_mut(rejection.entity) else {
            continue;
        };
        if !held_resynced.contains(&rejection.entity) {
            held_resynced.push(rejection.entity);
            send_held_item(&mut session, inventory);
        }
        let mut cells = cells_to_resend(rejection, &level, &registry, view.dimension);
        cells.retain(|cell| resent.insert((rejection.entity, *cell)));
        let blocks = authoritative_blocks(&level, view.dimension, &cells);
        debug!(
            "resync after rejected {:?} ({:?}) at {} target {}: {} block updates",
            rejection.kind,
            rejection.reason,
            rejection.position,
            rejection.target,
            blocks.len()
        );
        for block in &blocks {
            session.send(update_block_packet(block, RESYNC_FLAGS));
            if block.layer == 0
                && let Some(packet) = at
                    .get(view.dimension, block.pos.into())
                    .and_then(|entity| client.get(entity).ok())
                    .and_then(|nbt| block_actor_data_packet(block.pos.into(), nbt))
            {
                session.send(packet);
            }
        }
    }
}

pub fn broadcast_block_updates(mut reader: MessageReader<BlockUpdated>, mut query: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut query {
            if view.may_hold(msg.dimension, msg.pos.into()) {
                session.send(update_block_packet(msg, BROADCAST_FLAGS));
            }
        }
    }
}

pub fn translate_block_effects(mut reader: MessageReader<BlockEffectRequest>, mut writer: MessageWriter<LevelEventRequest>) {
    for message in reader.read() {
        let (event, data) = match message.effect {
            BlockEffect::Destroyed => (LevelEvent::ParticlesDestroyBlock, message.data),
            BlockEffect::DestroyedSilently => (LevelEvent::ParticlesDestroyBlockNoSound, message.data),
            BlockEffect::CrackingStarted => (LevelEvent::StartBlockCracking, message.data),
            BlockEffect::CrackingChanged => (LevelEvent::UpdateBlockCracking, message.data),
            BlockEffect::CrackingStopped => (LevelEvent::StopBlockCracking, message.data),
            BlockEffect::Cracking { face } => (LevelEvent::ParticlesCrackBlock, message.data | (face << 24)),
        };
        writer.write(LevelEventRequest {
            dimension: message.dimension_id,
            event_id: event as i32,
            position: message.position,
            data,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_edit::RejectReason;

    fn rejection(position: IVec3, target: IVec3) -> BlockEditRejected {
        BlockEditRejected {
            entity: Entity::PLACEHOLDER,
            position,
            target,
            kind: BlockActionKind::Place,
            reason: RejectReason::Occupied,
            predicted: true,
        }
    }

    fn position(x: i32) -> NetworkBlockPosition {
        NetworkBlockPosition { x, y: 0, z: 0 }
    }

    fn start_break(x: i32) -> BedrockProtocol {
        BedrockProtocol::PlayerActionPacket(
            PlayerActionPacket {
                player_runtime_id: bedrock::protocol::v662::types::ActorRuntimeID(1),
                action: PlayerActionType::StartDestroyBlock,
                block_position: position(x),
                result_pos: position(x),
                face: 1,
            }
            .into(),
        )
    }

    fn place(x: i32) -> BedrockProtocol {
        BedrockProtocol::InventoryTransactionPacket(
            InventoryTransactionPacket {
                legacy_request_id: 0,
                legacy_set_item_slots: None,
                actions: vec![],
                data: InventoryTransactionData::ItemUse(bedrock::protocol::v2193::types::ItemUseTransactionData {
                    action_type: ItemUseInventoryTransactionType::Place as i32,
                    trigger_type: 0,
                    block_position: position(x),
                    block_face: 1,
                    hotbar_slot: 0,
                    hand: 0,
                    held_item: crate::item::item_stack::ItemStack::default().to_descriptor(None),
                    player_position: (0.0, 0.0, 0.0),
                    click_position: (0.0, 0.0, 0.0),
                    block_runtime_id: 0,
                    client_prediction: 0,
                    client_cooldown_state: 0,
                }),
            }
            .into(),
        )
    }

    #[test]
    fn block_actions_from_different_packet_types_keep_their_arrival_order() {
        use crate::network::handler::RawPacketReceived;
        use crate::protocol::PacketRoutingAppExt;
        use bevy_app::{App, Update};
        use bevy_ecs::message::Messages;

        let mut app = App::new();
        app.add_message::<RawPacketReceived>()
            .add_message::<BlockActionRequest>()
            .route_packet::<PlayerActionPacket<BedrockProtocol>>()
            .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .route_packet::<PlayerAuthInputPacket<BedrockProtocol>>();
        let router = chorus_network::protocol::routing::packet_router(app.world_mut());
        app.add_systems(Update, (router, decode_block_actions).chain());
        let player = app.world_mut().spawn_empty().id();
        for packet in [place(1), start_break(2), start_break(3), place(4)] {
            app.world_mut().write_message(RawPacketReceived { entity: player, packet });
        }
        app.update();

        let decoded: Vec<(i32, bool)> = app
            .world()
            .resource::<Messages<BlockActionRequest>>()
            .iter_current_update_messages()
            .map(|message| (message.position.x, matches!(message.action, BlockAction::Place)))
            .collect();
        assert_eq!(decoded, vec![(1, true), (2, false), (3, false), (4, true)]);
    }

    #[test]
    fn an_item_use_the_client_did_not_predict_decodes_as_unpredicted() {
        use crate::network::handler::RawPacketReceived;
        use crate::protocol::PacketRoutingAppExt;
        use bevy_app::{App, Update};
        use bevy_ecs::message::Messages;

        let mut app = App::new();
        app.add_message::<RawPacketReceived>()
            .add_message::<BlockActionRequest>()
            .route_packet::<PlayerActionPacket<BedrockProtocol>>()
            .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .route_packet::<PlayerAuthInputPacket<BedrockProtocol>>();
        let router = chorus_network::protocol::routing::packet_router(app.world_mut());
        app.add_systems(Update, (router, decode_block_actions).chain());
        let player = app.world_mut().spawn_empty().id();
        for packet in [place(1), start_break(2)] {
            app.world_mut().write_message(RawPacketReceived { entity: player, packet });
        }
        app.update();

        let predicted: Vec<bool> = app
            .world()
            .resource::<Messages<BlockActionRequest>>()
            .iter_current_update_messages()
            .map(|message| message.predicted)
            .collect();
        assert_eq!(predicted, vec![false, true]);
    }

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn a_rejected_break_resyncs_the_clicked_block_and_the_cell_with_the_blocks_above_and_below() {
        let cells = resync_cells(&BlockEditRejected {
            kind: BlockActionKind::Break,
            ..rejection(IVec3::new(8, 4, 8), IVec3::new(8, 3, 8))
        });
        assert_eq!(cells, [IVec3::new(8, 3, 8), IVec3::new(8, 4, 8), IVec3::new(8, 2, 8), IVec3::new(8, 5, 8),]);
    }

    #[test]
    fn a_rejected_place_also_resyncs_every_side_the_client_could_have_placed_against() {
        let cells = resync_cells(&rejection(IVec3::new(8, 4, 8), IVec3::new(8, 4, 8)));
        assert_eq!(cells.len(), 7);
        for side in [
            IVec3::new(9, 4, 8),
            IVec3::new(7, 4, 8),
            IVec3::new(8, 4, 9),
            IVec3::new(8, 4, 7),
            IVec3::new(8, 5, 8),
            IVec3::new(8, 3, 8),
        ] {
            assert!(cells.contains(&side), "{side}");
        }
    }

    #[test]
    fn a_horizontally_offset_cell_adds_its_own_column() {
        let cells = resync_cells(&BlockEditRejected {
            kind: BlockActionKind::Break,
            ..rejection(IVec3::new(9, 4, 8), IVec3::new(8, 4, 8))
        });
        assert_eq!(cells.len(), 6);
        assert_eq!(cells[0], IVec3::new(8, 4, 8));
        assert_eq!(cells[3], IVec3::new(9, 4, 8));
        assert!(!cells.contains(&IVec3::new(8, 4, 9)));
    }

    #[test]
    fn the_authoritative_blocks_cover_both_layers_of_every_loaded_cell() {
        let registry = registry();
        let level = crate::block_edit::tests::flat_dimension(&registry);
        let cells = resync_cells(&rejection(IVec3::new(9, 4, 8), IVec3::new(8, 3, 8)));
        let blocks = authoritative_blocks(&level, DimensionId(0), &cells);
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let air = registry.air();
        let at = |position: IVec3| blocks.iter().find(|block| IVec3::from(block.pos) == position).map(|block| block.block);
        assert_eq!(at(IVec3::new(9, 4, 8)), Some(air));
        assert_eq!(at(IVec3::new(8, 3, 8)), Some(stone));
        assert_eq!(blocks.len(), cells.len() * LAYERS);
        assert!(blocks.iter().filter(|block| block.layer == 1).all(|block| block.block == air));
    }

    #[test]
    fn a_refused_break_only_resends_neighbours_that_could_have_followed_it() {
        let registry = registry();
        let mut level = crate::block_edit::tests::flat_dimension(&registry);
        let target = IVec3::new(8, 3, 8);
        let refused = BlockEditRejected {
            kind: BlockActionKind::Break,
            ..rejection(target, target)
        };
        assert_eq!(cells_to_resend(&refused, &level, &registry, DimensionId(0)), [target]);
        let torch = registry.get_block_id("minecraft:torch").unwrap();
        level.set_block((target + IVec3::Y).into(), 0, torch);
        assert_eq!(cells_to_resend(&refused, &level, &registry, DimensionId(0)), [target, target + IVec3::Y]);
    }

    #[test]
    fn cells_in_unloaded_chunks_are_skipped() {
        let registry = registry();
        let level = crate::block_edit::tests::flat_dimension(&registry);
        let blocks = authoritative_blocks(&level, DimensionId(0), &[IVec3::new(4000, 4, 4000)]);
        assert!(blocks.is_empty());
    }
}
