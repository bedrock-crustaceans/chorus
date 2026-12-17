use super::hopper::{Collection, TransferCooldown};
use super::inventory::{BlockEntityData, Contents};
use crate::actor::viewers::Despawn;
use crate::block::component::hopper_component::HopperComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::recipe_registry::RecipeRegistry;
use crate::level::block_entity::BlockEntityAt;
use crate::level::{DimensionAccess, DimensionId, Dimensions};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, DetectChangesMut, Entity, Query, Res, Without};
use chorus_game::inventory::container::BlockContainerChanged;
use glam::IVec3;
use rustc_hash::FxHashSet;

pub fn collect_dropped_items(
    mut collections: MessageReader<Collection>,
    level: Dimensions,
    mut containers: BlockEntityData,
    mut hoppers: (BlockEntityAt, Query<&mut TransferCooldown>),
    block_registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    recipes: Res<RecipeRegistry>,
    mut dropped: Query<(Entity, &Transform, &DimensionId, &mut ItemEntity), Without<Despawn>>,
    mut changed: MessageWriter<BlockContainerChanged>,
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
        let stack = item.stack().clone();
        let Some(mut contents) = Contents::read(&level, &containers, &block_registry, *dimension, hopper) else {
            continue;
        };
        let moved = (0..stack.count).take_while(|_| contents.insert_one(&items, &recipes, &stack, BlockFace::Up)).count() as u16;
        if moved == 0 {
            continue;
        }
        contents.write(&mut containers, *dimension);
        changed.write(BlockContainerChanged {
            dimension_id: *dimension,
            position: hopper,
        });
        waiting.remove(&(*dimension, hopper));
        cool_down(&mut hoppers, &level, &block_registry, *dimension, hopper);
        item.take(moved);
        if item.stack().count == 0 {
            commands.entity(entity).insert(Despawn);
        }
    }
}

fn cool_down((at, cooldowns): &mut (BlockEntityAt, Query<&mut TransferCooldown>), level: &Dimensions, blocks: &BlockRegistry, dimension: DimensionId, hopper: IVec3) {
    let Some(component) = level.get_block(dimension, hopper.into(), 0).and_then(|block| blocks.component::<HopperComponent>(block)) else {
        return;
    };
    if let Some(mut cooldown) = at.get(dimension, hopper).and_then(|entity| cooldowns.get_mut(entity).ok()) {
        cooldown.set_if_neq(TransferCooldown(component.cooldown));
    }
}
