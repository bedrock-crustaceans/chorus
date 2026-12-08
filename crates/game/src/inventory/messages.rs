use crate::block::component::window_component::WindowKind;
use crate::item::item_stack::ItemStack;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;

#[derive(Message, Clone, Debug)]
pub enum InventoryActivity {
    Opened { entity: Entity, container_id: u32 },
    Closed { entity: Entity, container_id: u32 },
    HeldItemChanged { entity: Entity, slot: u8 },
    Dropped { entity: Entity, stack: ItemStack, randomly: bool },
    ExperienceEarned { entity: Entity, amount: i32 },
    OfferCrafted { entity: Entity, window: WindowKind },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct InventoryChanged {
    pub entity: Entity,
}
