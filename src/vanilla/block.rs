use crate::level::{BlockUpdatedMessage, Level, LevelEventMessage, LevelSoundMessage};
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::server_auth::block::{BlockAction, BlockActionMessage};
use crate::server_auth::block::{BlockEditRejected, BlockEffect, BlockEffectMessage};
use bedrock::protocol::v662::enums::{ItemUseInventoryTransactionType, PlayerActionType};
use bedrock::protocol::v662::packets::{LevelEventPacket, UpdateBlockPacket};
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v766::enums::LevelEvent;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v1001::packets::LevelSoundEventPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use glam::IVec3;
use tracing::debug;

fn map_action(action: &PlayerActionType) -> Option<BlockAction> {
    match action {
        PlayerActionType::CrackBlock => Some(BlockAction::Crack),
        PlayerActionType::StartDestroyBlock => Some(BlockAction::StartBreak),
        PlayerActionType::ContinueDestroyBlock => Some(BlockAction::ContinueBreak),
        PlayerActionType::AbortDestroyBlock => Some(BlockAction::AbortBreak),
        PlayerActionType::StopDestroyBlock => Some(BlockAction::StopBreak),
        PlayerActionType::PredictDestroyBlock | PlayerActionType::CreativeDestroyBlock => Some(BlockAction::FinishBreak),
        _ => None,
    }
}

pub fn decode_block_actions(mut packet_reader: MessageReader<PacketReceivedMessage>, mut action_writer: MessageWriter<BlockActionMessage>) {
    for ev in packet_reader.read() {
        match &ev.packet {
            BedrockProtocol::PlayerActionPacket(packet) => {
                if let Some(action) = map_action(&packet.action) {
                    action_writer.write(BlockActionMessage {
                        entity: ev.entity,
                        action,
                        position: IVec3::new(packet.block_position.x, packet.block_position.y, packet.block_position.z),
                        face: packet.face,
                        slot: None,
                    });
                }
            }
            BedrockProtocol::InventoryTransactionPacket(packet) => {
                if let InventoryTransactionData::ItemUse(data) = &packet.data
                    && data.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
                {
                    action_writer.write(BlockActionMessage {
                        entity: ev.entity,
                        action: BlockAction::Place,
                        position: IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
                        face: data.block_face as i32,
                        slot: u8::try_from(data.hotbar_slot).ok(),
                    });
                }
            }
            // only populated when the client runs with server authoritative block breaking
            BedrockProtocol::PlayerAuthInputPacket(packet) => {
                if let Some(transaction) = &packet.item_use_transaction
                    && transaction.item_use.action_type as u32 == ItemUseInventoryTransactionType::Place as u32
                {
                    let data = &transaction.item_use;
                    action_writer.write(BlockActionMessage {
                        entity: ev.entity,
                        action: BlockAction::Place,
                        position: IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
                        face: data.block_face as i32,
                        slot: u8::try_from(data.hotbar_slot).ok(),
                    });
                }
                for (action, kind) in packet
                    .player_block_actions
                    .iter()
                    .flatten()
                    .filter_map(|action| map_action(&action.action_type).map(|kind| (action, kind)))
                {
                    action_writer.write(BlockActionMessage {
                        entity: ev.entity,
                        action: kind,
                        position: IVec3::new(action.position.x, action.position.y, action.position.z),
                        face: action.facing,
                        slot: None,
                    });
                }
            }
            _ => {}
        }
    }
}

pub fn broadcast_level_events(mut reader: MessageReader<LevelEventMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != msg.dimension_id {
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

pub fn broadcast_level_sounds(mut reader: MessageReader<LevelSoundMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != msg.dimension_id {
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

pub fn authoritative_blocks(level: &Level, dimension: i32, cells: &[IVec3]) -> Vec<BlockUpdatedMessage> {
    cells
        .iter()
        .flat_map(|cell| RESYNC_LAYERS.map(|layer| (*cell, layer)))
        .filter_map(|(cell, layer)| {
            let block_id = level.get_block(dimension, cell.x, cell.y, cell.z, layer)?;
            Some(BlockUpdatedMessage {
                dimension_id: dimension,
                x: cell.x,
                y: cell.y,
                z: cell.z,
                layer,
                block_id,
            })
        })
        .collect()
}

fn update_block_packet(message: &BlockUpdatedMessage) -> BedrockProtocol {
    BedrockProtocol::UpdateBlockPacket(
        UpdateBlockPacket {
            block_position: NetworkBlockPosition {
                x: message.x,
                y: message.y,
                z: message.z,
            },
            block_runtime_id: message.block_id as u32,
            flags: 0xB,
            layer: message.layer as u32,
        }
        .into(),
    )
}

pub fn resync_rejected_edits(mut reader: MessageReader<BlockEditRejected>, level: Res<Level>, mut players: Query<(&mut Session, &ChunkView)>) {
    for rejection in reader.read() {
        let Ok((mut session, view)) = players.get_mut(rejection.entity) else {
            continue;
        };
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

pub fn broadcast_block_updates(mut reader: MessageReader<BlockUpdatedMessage>, mut query: Query<(&mut Session, &ChunkView)>) {
    for msg in reader.read() {
        for (mut session, view) in &mut query {
            if view.dimension != msg.dimension_id {
                continue;
            }
            session.send(update_block_packet(msg));
        }
    }
}

pub fn translate_block_effects(mut reader: MessageReader<BlockEffectMessage>, mut writer: MessageWriter<LevelEventMessage>) {
    for message in reader.read() {
        let (event, data) = match message.effect {
            BlockEffect::Destroyed => (LevelEvent::ParticlesDestroyBlock, message.data),
            BlockEffect::CrackingStarted => (LevelEvent::StartBlockCracking, message.data),
            BlockEffect::CrackingStopped => (LevelEvent::StopBlockCracking, message.data),
            BlockEffect::Cracking { face } => (LevelEvent::ParticlesCrackBlock, message.data | (face << 24)),
        };
        writer.write(LevelEventMessage {
            dimension_id: message.dimension_id,
            event_id: event as i32,
            position: message.position,
            data,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::block_registry::BlockRegistry;
    use crate::server_auth::block::{BlockActionKind, RejectReason};

    fn rejection(position: IVec3, target: IVec3) -> BlockEditRejected {
        BlockEditRejected {
            entity: Entity::PLACEHOLDER,
            position,
            target,
            kind: BlockActionKind::Place,
            reason: RejectReason::Occupied,
        }
    }

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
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
        let level = crate::server_auth::block::tests::flat_level(&registry);
        let cells = resync_cells(&rejection(IVec3::new(8, 4, 8), IVec3::new(8, 3, 8)));
        let blocks = authoritative_blocks(&level, 0, &cells);
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let air = registry.air();
        let at = |position: IVec3, layer: usize| {
            blocks
                .iter()
                .find(|block| IVec3::new(block.x, block.y, block.z) == position && block.layer == layer)
                .map(|block| block.block_id)
        };
        assert_eq!(at(IVec3::new(8, 4, 8), 0), Some(air));
        assert_eq!(at(IVec3::new(8, 3, 8), 0), Some(stone));
        assert_eq!(at(IVec3::new(8, 4, 8), 1), Some(air));
        assert_eq!(blocks.len(), cells.len() * 2);
    }

    #[test]
    fn cells_in_unloaded_chunks_are_skipped() {
        let registry = registry();
        let level = crate::server_auth::block::tests::flat_level(&registry);
        let blocks = authoritative_blocks(&level, 0, &[IVec3::new(4000, 4, 4000)]);
        assert!(blocks.is_empty());
    }
}
