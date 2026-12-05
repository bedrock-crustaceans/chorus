use crate::block::BlockId;
use crate::block::component::crafting_table_component::CraftingTableComponent;
use crate::inventory::InventoryActivity;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::enums::ContainerID;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::prelude::{Component, Entity};
use glam::IVec3;

pub const WORKBENCH_WINDOW: ContainerID = ContainerID(3);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenWorkbench {
    pub window: ContainerID,
    pub dimension: DimensionId,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WorkbenchOpened {
    pub entity: Entity,
    pub open: OpenWorkbench,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct OpenWorkbenchRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
}

pub fn is_workbench(blocks: &BlockRegistry, block_id: BlockId) -> bool {
    blocks.component::<CraftingTableComponent>(block_id).is_some()
}

pub fn settle_grid(entity: Entity, inventory: &mut PlayerInventory, items: &ItemRegistry, dropped: &mut MessageWriter<InventoryActivity>) -> bool {
    if inventory.craft().slots().iter().all(ItemStack::is_empty) {
        return false;
    }

    for stack in return_crafting_grid(inventory, items) {
        dropped.write(InventoryActivity::Dropped { entity, stack, randomly: false });
    }
    true
}

pub fn return_crafting_grid(inventory: &mut PlayerInventory, items: &ItemRegistry) -> Vec<ItemStack> {
    let mut leftovers = Vec::new();
    for stack in inventory.craft_mut().take_all() {
        if !inventory.main_mut().add(stack.clone(), items.max_stack_size(stack.id)) {
            leftovers.push(stack);
        }
    }

    leftovers
}
