use crate::block::BlockId;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::liquid_component::liquid_of;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Component as EcsComponent;
use glam::IVec3;

pub use crate::world::explosion::{RAY_STEP, reached_blocks};

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Ignition {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub explosive: ExplosiveComponent,
}

pub fn explosive(blocks: &BlockRegistry, block: BlockId) -> Option<ExplosiveComponent> {
    blocks.component::<ExplosiveComponent>(block).copied()
}

pub fn explosive_item(blocks: &BlockRegistry, item: &str) -> Option<ExplosiveComponent> {
    explosive(blocks, blocks.block_for_item(item)?)
}

pub fn ignites(blocks: &BlockRegistry, block: BlockId, item: &str) -> bool {
    blocks
        .component::<InteractableComponent>(block)
        .is_some_and(|interactable| interactable.items.iter().any(|own| own.as_ref() == item))
}

#[derive(EcsComponent, Clone, Copy, Debug)]
pub struct PrimedTnt {
    pub fuse: u32,
    pub radius: f32,
}

pub fn is_liquid(blocks: &BlockRegistry, block: BlockId) -> bool {
    liquid_of(blocks, block).is_some()
}
