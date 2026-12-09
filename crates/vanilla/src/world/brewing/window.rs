use super::state::{BREWING_SLOTS, BOTTLE_SLOTS, BrewingStandState, FIRST_BOTTLE_SLOT, FUEL_SLOT, INGREDIENT_SLOT};
use crate::inventory::Inventory;
use crate::inventory::block_window::{self, BlockWindow};
use crate::inventory::window::{Window, WindowBehavior};
use crate::item::item_stack::ItemStack;
use crate::protocol::BedrockProtocol;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::ActiveBlockEntities;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::ContainerSetDataPacket;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::{ContainerEnumName, ContainerType};
use bevy_ecs::prelude::{Entity, World};

const DATA_BREW_TIME: i32 = 0;
const DATA_FUEL_AMOUNT: i32 = 1;
const DATA_FUEL_TOTAL: i32 = 2;

fn slot_container(slot: usize) -> Option<(ContainerEnumName, usize)> {
    match slot {
        INGREDIENT_SLOT => Some((ContainerEnumName::BrewingStandInputContainer, 0)),
        FIRST_BOTTLE_SLOT..=3 => Some((ContainerEnumName::BrewingStandResultContainer, slot - FIRST_BOTTLE_SLOT)),
        FUEL_SLOT => Some((ContainerEnumName::BrewingStandFuelContainer, 0)),
        _ => None,
    }
}

pub fn slot_of(container: &ContainerEnumName, slot: usize) -> Option<usize> {
    match container {
        ContainerEnumName::BrewingStandInputContainer => (slot == 0).then_some(INGREDIENT_SLOT),
        ContainerEnumName::BrewingStandResultContainer => (slot < BOTTLE_SLOTS).then_some(FIRST_BOTTLE_SLOT + slot),
        ContainerEnumName::BrewingStandFuelContainer => (slot == 0 || slot == FUEL_SLOT).then_some(FUEL_SLOT),
        _ => None,
    }
}

fn slot_packet(window: ContainerID, inventory: &Inventory, slot: usize) -> Option<BedrockProtocol> {
    let (container, local) = slot_container(slot)?;
    let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
    Some(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: local as u32,
            container_name_data: Some(FullContainerName { container, dynamic_id: None }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot))),
        }
        .into(),
    ))
}

pub struct BrewingWindow;

impl WindowBehavior for BrewingWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::BrewingStand
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        slot_of(container, slot)
    }

    fn accepts(&self, _items: &ItemRegistry, recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        match slot {
            INGREDIENT_SLOT => recipes.brewing().is_ingredient(stack),
            FIRST_BOTTLE_SLOT..=3 => stack.count == 1 && recipes.brewing().is_bottle(stack),
            FUEL_SLOT => recipes.brewing().fuel_uses(stack).is_some(),
            _ => false,
        }
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (0..BREWING_SLOTS).filter_map(|slot| slot_packet(window, inventory, slot)).collect()
    }

    fn data_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        let (Some(open), Some(BlockWindow(key))) = (world.get::<Window>(window), world.get::<BlockWindow>(window)) else {
            return Vec::new();
        };
        let Some(stand) = world.resource::<ActiveBlockEntities>().state::<BrewingStandState>(key) else {
            return Vec::new();
        };
        [(DATA_BREW_TIME, stand.brew_time), (DATA_FUEL_AMOUNT, stand.fuel_amount), (DATA_FUEL_TOTAL, stand.fuel_total)]
            .into_iter()
            .map(|(id, value)| {
                BedrockProtocol::ContainerSetDataPacket(
                    ContainerSetDataPacket {
                        container_id: open.id,
                        id,
                        value: i32::from(value),
                    }
                    .into(),
                )
            })
            .collect()
    }

    fn open(&self, world: &mut World, window: Entity) -> bool {
        block_window::open_stored(world, window)
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
    }

    fn inventory(&self, world: &World, window: Entity) -> Option<Inventory> {
        block_window::stored_inventory(world, window)
    }

    fn commit(&self, world: &mut World, window: Entity, edited: Inventory) {
        block_window::commit_stored(world, window, edited);
    }

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}
