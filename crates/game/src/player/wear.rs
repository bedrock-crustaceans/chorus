use crate::inventory::PlayerInventory;
use crate::player::tool::{Tool, ToolKind};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearTarget {
    Main(usize),
    Offhand(usize),
    Armor(usize),
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemWearRequest {
    pub entity: Entity,
    pub target: WearTarget,
    pub amount: i32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemWorn {
    pub entity: Entity,
    pub target: WearTarget,
}

pub fn block_break_wear(kind: ToolKind) -> i32 {
    if kind == ToolKind::Sword { 2 } else { 1 }
}

pub fn held_wear(entity: Entity, inventory: &PlayerInventory, items: &ItemRegistry, amount_for: impl Fn(ToolKind) -> i32) -> Option<ItemWearRequest> {
    let held = inventory.held_item();
    if held.is_empty() {
        return None;
    }
    let tool = items.identifier(held.id).and_then(Tool::from_item)?;
    let amount = amount_for(tool.kind);
    (amount > 0).then_some(ItemWearRequest {
        entity,
        target: WearTarget::Main(inventory.held_slot() as usize),
        amount,
    })
}
