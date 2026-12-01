use super::engine::Collection;
use super::table::RedstoneBlocks;
use crate::actor::viewers::Despawn;
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::player::persistence::stored_item;
use crate::registry::block_registry::BlockRegistry;
use crate::world::container::BlockEntityChangedMessage;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Query, Res, ResMut, Without};
use glam::IVec3;
use rustc_hash::FxHashSet;

use super::inventory::{Contents, sync_active_containers};
use crate::world::block_entity::ActiveBlockEntities;

pub fn collect_dropped_items(
    mut collections: MessageReader<Collection>,
    mut level: ResMut<Level>,
    blocks: Res<RedstoneBlocks>,
    block_registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut dropped: Query<(Entity, &Transform, &DimensionId, &mut ItemEntity), Without<Despawn>>,
    mut changed: MessageWriter<BlockEntityChangedMessage>,
    mut active: ResMut<ActiveBlockEntities>,
    mut commands: Commands,
) {
    let mut waiting: FxHashSet<(i32, IVec3)> = collections.read().map(|collection| (collection.dimension, collection.hopper)).collect();
    if waiting.is_empty() {
        return;
    }
    for (entity, transform, dimension, mut item) in &mut dropped {
        if !item.can_be_picked_up() {
            continue;
        }
        let hopper = transform.position.floor().as_ivec3() - IVec3::Y;
        if !waiting.contains(&(dimension.0, hopper)) {
            continue;
        }
        let Some(stored) = stored_item(&item.stack(), &items, &block_registry) else {
            continue;
        };
        let Some(mut contents) = Contents::read(&level, &blocks, dimension.0, hopper) else {
            continue;
        };
        let moved = (0..item.stack().count).take_while(|_| contents.insert_one(&blocks, &stored, BlockFace::Up)).count() as u16;
        if moved == 0 {
            continue;
        }
        contents.write(&mut level, dimension.0);
        sync_active_containers(&level, &blocks, &items, &mut active, &[(dimension.0, hopper)]);
        changed.write(BlockEntityChangedMessage {
            dimension_id: dimension.0,
            position: hopper,
        });
        waiting.remove(&(dimension.0, hopper));
        item.take(moved);
        if item.stack().count == 0 {
            commands.entity(entity).insert(Despawn);
        }
    }
}
