use super::engine::Collection;
use crate::actor::viewers::Despawn;
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::recipe_registry::RecipeRegistry;
use crate::level::DimensionId;
use crate::level::DimensionsMut;
use crate::player::persistence::stored_item;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Query, Res, ResMut, Without};
use chorus_game::inventory::container::BlockEntityChanged;
use glam::IVec3;
use rustc_hash::FxHashSet;

use super::inventory::{Contents, sync_active_containers};
use crate::world::block_entity::ActiveBlockEntities;

pub fn collect_dropped_items(
    mut collections: MessageReader<Collection>,
    mut level: DimensionsMut,
    block_registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    mut dropped: Query<(Entity, &Transform, &DimensionId, &mut ItemEntity), Without<Despawn>>,
    mut changed: MessageWriter<BlockEntityChanged>,
    mut active: ResMut<ActiveBlockEntities>,
    mut commands: Commands,
) {
    let mut waiting: FxHashSet<(DimensionId, IVec3)> = collections.read().map(|collection| (collection.dimension, collection.hopper)).collect();
    if waiting.is_empty() {
        return;
    }
    for (entity, transform, dimension, mut item) in &mut dropped {
        if !item.can_be_picked_up() {
            continue;
        }
        let hopper = transform.position.floor().as_ivec3() - IVec3::Y;
        if !waiting.contains(&(*dimension, hopper)) {
            continue;
        }
        let Some(stored) = stored_item(&item.stack(), &items, &block_registry) else {
            continue;
        };
        let Some(mut contents) = Contents::read(&level, &block_registry, *dimension, hopper) else {
            continue;
        };
        let moved = (0..item.stack().count).take_while(|_| contents.insert_one(&items, &recipes, &stored, BlockFace::Up)).count() as u16;
        if moved == 0 {
            continue;
        }
        contents.write(&mut level, *dimension);
        sync_active_containers(&level, &block_registry, &items, &mut active, &[(*dimension, hopper)]);
        changed.write(BlockEntityChanged {
            dimension_id: *dimension,
            position: hopper,
        });
        waiting.remove(&(*dimension, hopper));
        item.take(moved);
        if item.stack().count == 0 {
            commands.entity(entity).insert(Despawn);
        }
    }
}
