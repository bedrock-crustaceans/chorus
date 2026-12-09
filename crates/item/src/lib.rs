pub mod armor;
pub mod brewing;
pub mod component;
pub mod durability;
pub mod item_data;
pub mod item_entity;
pub mod item_registry;
pub mod item_stack;
pub mod recipe;
pub mod recipe_registry;
pub mod repair;
pub mod smelting;
pub mod stack_size;

use bevy_ecs::prelude::{Entity, Message};
use chorus_core::DimensionId;

#[derive(Message, Clone, Debug)]
pub struct ItemTaken {
    pub item_entity: Entity,
    pub dimension_id: DimensionId,
    pub item_unique_id: i64,
    pub item_runtime_id: u64,
    pub player_runtime_id: u64,
}
