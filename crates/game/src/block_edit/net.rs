use crate::block_edit::{BlockAction, BlockActionRequest};
use crate::block_edit::{BlockActionKind, BlockEditRejected, BlockEffect, BlockEffectRequest};
use crate::inventory::PlayerInventory;
use crate::inventory::net::send_slot;
use crate::level::DimensionId;
use crate::level::{BlockUpdated, Level, LevelEventRequest, LevelSoundRequest};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::{BedrockProtocol, PacketReceived, write_in_arrival_order};
use bedrock::protocol::v662::enums::ContainerID;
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
use bedrock::protocol::v2259::enums::PlayerActionType;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use glam::IVec3;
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
                },
            ));
        }
    }
    for ev in transactions.read() {
        if let InventoryTransactionData::ItemUse(data) = &ev.packet.data
            && data.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
        {
            decoded.push((
                ev.sequence,
                BlockActionRequest {
                    entity: ev.entity,
                    action: BlockAction::Place,
                    position: IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
                    face: data.block_face as i32,
                    slot: u8::try_from(data.hotbar_slot).ok(),
                },
            ));
        }
    }
    for ev in inputs.read() {
        let packet = &ev.packet;
        if let Some(transaction) = &packet.item_use_transaction
            && transaction.item_use.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
        {
            let data = &transaction.item_use;
            decoded.push((
                ev.sequence,
                BlockActionRequest {
                    entity: ev.entity,
                    action: BlockAction::Place,
                    position: IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
                    face: data.block_face as i32,
                    slot: u8::try_from(data.hotbar_slot).ok(),
                },
            ));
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
                    actor_identifier: ":".to_string(),
                    is_baby_mob: false,
                    is_global: false,
                    entity_unique_id: u64::MAX,
                    fire_at_position: None,
                }
                .into(),
            ));
        }
    }
}

const RESYNC_LAYERS: [usize; 2] = [0, 1];
const RESYNC_NEIGHBOURS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

pub fn resync_cells(rejection: &BlockEditRejected) -> Vec<IVec3> {
    let mut cells = vec![rejection.position, rejection.target];
    for offset in RESYNC_NEIGHBOURS {
        let neighbour = rejection.position + offset;
        if !cells.contains(&neighbour) {
            cells.push(neighbour);
        }
    }
    cells.dedup();
    cells
}

pub fn authoritative_blocks(level: &Level, dimension: DimensionId, cells: &[IVec3]) -> Vec<BlockUpdated> {
    cells
        .iter()
        .flat_map(|cell| RESYNC_LAYERS.map(|layer| (*cell, layer)))
        .filter_map(|(cell, layer)| {
            let block_id = level.get_block(dimension, cell.into(), layer)?;
            Some(BlockUpdated {
                dimension,
                pos: cell.into(),
                layer,
                block: block_id,
            })
        })
        .collect()
}

fn update_block_packet(message: &BlockUpdated) -> BedrockProtocol {
    BedrockProtocol::UpdateBlockPacket(
        UpdateBlockPacket {
            block_position: NetworkBlockPosition {
                x: message.pos.x,
                y: message.pos.y,
                z: message.pos.z,
            },
            block_runtime_id: message.block.raw() as u32,
            flags: 0xB,
            layer: message.layer as u32,
        }
        .into(),
    )
}

pub fn resync_rejected_edits(mut reader: MessageReader<BlockEditRejected>, level: Res<Level>, mut players: Query<(&mut Session, &ChunkView, &PlayerInventory)>) {
    let mut held_resynced = Vec::new();
    for rejection in reader.read() {
        let Ok((mut session, view, inventory)) = players.get_mut(rejection.entity) else {
            continue;
        };
        if rejection.kind == BlockActionKind::Place && !held_resynced.contains(&rejection.entity) {
            held_resynced.push(rejection.entity);
            send_slot(&mut session, inventory, ContainerID::INVENTORY, inventory.held_slot() as usize);
        }
        let blocks = authoritative_blocks(&level, view.dimension, &resync_cells(rejection));
        debug!(
            "resync after rejected {:?} ({:?}) at {} target {}: {} block updates",
            rejection.kind,
            rejection.reason,
            rejection.position,
            rejection.target,
            blocks.len()
        );
        for block in &blocks {
            session.send(update_block_packet(block));
        }
    }
}

pub fn broadcast_block_updates(mut reader: MessageReader<BlockUpdated>, mut query: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut query {
            if view.dimension != msg.dimension {
                continue;
            }
            session.send(update_block_packet(msg));
        }
    }
}

pub fn translate_block_effects(mut reader: MessageReader<BlockEffectRequest>, mut writer: MessageWriter<LevelEventRequest>) {
    for message in reader.read() {
        let (event, data) = match message.effect {
            BlockEffect::Destroyed => (LevelEvent::ParticlesDestroyBlock, message.data),
            BlockEffect::CrackingStarted => (LevelEvent::StartBlockCracking, message.data),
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
    use crate::block_edit::{BlockActionKind, RejectReason};
    use crate::registry::block_registry::BlockRegistry;

    fn rejection(position: IVec3, target: IVec3) -> BlockEditRejected {
        BlockEditRejected {
            entity: Entity::PLACEHOLDER,
            position,
            target,
            kind: BlockActionKind::Place,
            reason: RejectReason::Occupied,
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

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn a_rejection_resyncs_the_cell_the_target_and_the_neighbours() {
        let cells = resync_cells(&rejection(IVec3::new(8, 4, 8), IVec3::new(8, 3, 8)));
        assert_eq!(cells.len(), 7);
        assert_eq!(cells[0], IVec3::new(8, 4, 8));
        assert!(cells.contains(&IVec3::new(8, 3, 8)));
        assert!(cells.contains(&IVec3::new(9, 4, 8)));
        assert_eq!(cells.iter().filter(|cell| **cell == IVec3::new(8, 3, 8)).count(), 1);
    }

    #[test]
    fn a_replaced_target_is_not_listed_twice() {
        let cells = resync_cells(&rejection(IVec3::new(8, 4, 8), IVec3::new(8, 4, 8)));
        assert_eq!(cells.len(), 7);
    }

    #[test]
    fn the_authoritative_blocks_cover_both_layers_of_every_loaded_cell() {
        let registry = registry();
        let level = crate::block_edit::tests::flat_level(&registry);
        let cells = resync_cells(&rejection(IVec3::new(8, 4, 8), IVec3::new(8, 3, 8)));
        let blocks = authoritative_blocks(&level, DimensionId(0), &cells);
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let air = registry.air();
        let at = |position: IVec3, layer: usize| blocks.iter().find(|block| IVec3::from(block.pos) == position && block.layer == layer).map(|block| block.block);
        assert_eq!(at(IVec3::new(8, 4, 8), 0), Some(air));
        assert_eq!(at(IVec3::new(8, 3, 8), 0), Some(stone));
        assert_eq!(at(IVec3::new(8, 4, 8), 1), Some(air));
        assert_eq!(blocks.len(), cells.len() * 2);
    }

    #[test]
    fn cells_in_unloaded_chunks_are_skipped() {
        let registry = registry();
        let level = crate::block_edit::tests::flat_level(&registry);
        let blocks = authoritative_blocks(&level, DimensionId(0), &[IVec3::new(4000, 4, 4000)]);
        assert!(blocks.is_empty());
    }
}
