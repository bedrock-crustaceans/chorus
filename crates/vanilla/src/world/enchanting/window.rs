use crate::inventory::Inventory;
use crate::inventory::block_window;
use crate::inventory::window::{WindowBehavior, WindowBehaviors};
use crate::item::item_stack::ItemStack;
use crate::protocol::BedrockProtocol;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_ecs::prelude::{Entity, World};
use chorus_vanilla_data::window_kind;
use std::ops::Range;
use std::sync::Arc;

pub const INPUT_SLOT: usize = 14;
pub const MATERIAL_SLOT: usize = 15;
pub const MATERIAL: &str = "minecraft:lapis_lazuli";

const INPUT_SLOTS: Range<usize> = INPUT_SLOT..MATERIAL_SLOT + 1;

fn slot_container(slot: usize) -> Option<ContainerEnumName> {
    match slot {
        INPUT_SLOT => Some(ContainerEnumName::EnchantingInputContainer),
        MATERIAL_SLOT => Some(ContainerEnumName::EnchantingMaterialContainer),
        _ => None,
    }
}

fn slot_packet(window: ContainerID, inventory: &Inventory, slot: usize) -> Option<BedrockProtocol> {
    let container = slot_container(slot)?;
    let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
    Some(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: window.0 as u32,
            slot: 0,
            container_name_data: Some(FullContainerName { container, dynamic_id: None }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot))),
        }
        .into(),
    ))
}

pub struct EnchantingWindow;

impl WindowBehavior for EnchantingWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Enchantment
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn ui_slots(&self) -> &'static [Range<usize>] {
        std::slice::from_ref(&INPUT_SLOTS)
    }

    fn accepts(&self, items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        match slot {
            INPUT_SLOT => stack.count == 1,
            MATERIAL_SLOT => items.identifier(stack.id) == Some(MATERIAL),
            _ => false,
        }
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn ui_packets(&self, window: ContainerID, ui: &Inventory) -> Vec<BedrockProtocol> {
        (INPUT_SLOT..=MATERIAL_SLOT).filter_map(|slot| slot_packet(window, ui, slot)).collect()
    }

    fn open(&self, _world: &mut World, _window: Entity) -> bool {
        true
    }

    fn is_valid(&self, world: &World, window: Entity) -> bool {
        block_window::is_valid(world, window)
    }

    fn inventory(&self, _world: &World, _window: Entity) -> Option<Inventory> {
        Some(Inventory::new(0))
    }

    fn commit(&self, _world: &mut World, _window: Entity, _edited: Inventory) {}

    fn open_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::open_packets(self.container_type(), world, window)
    }

    fn close_packets(&self, world: &World, window: Entity) -> Vec<BedrockProtocol> {
        block_window::close_packets(self.container_type(), world, window)
    }
}

pub fn register(windows: &mut WindowBehaviors) {
    windows.register(window_kind::ENCHANTING_TABLE, Arc::new(EnchantingWindow));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::UI_SIZE;

    fn stack(items: &ItemRegistry, identifier: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect("item exists"),
            count,
            ..ItemStack::default()
        }
    }

    #[test]
    fn the_inputs_live_in_the_ui_inventory_and_no_container_is_open() {
        let owned = |slot: usize| EnchantingWindow.ui_slots().iter().any(|range| range.contains(&slot));
        assert!(owned(14) && owned(15));
        assert!(!owned(0) && !owned(13) && !owned(16));
        assert_eq!(EnchantingWindow.slot_of(&ContainerEnumName::EnchantingInputContainer, 14), None);
        assert_eq!(EnchantingWindow.slot_of(&ContainerEnumName::EnchantingMaterialContainer, 15), None);
    }

    #[test]
    fn the_input_takes_one_item_and_the_material_only_lapis() {
        let items = ItemRegistry::vanilla();
        let window = EnchantingWindow;
        let recipes = RecipeRegistry::default();
        assert!(window.accepts(&items, &recipes, INPUT_SLOT, &stack(&items, "minecraft:diamond_sword", 1)));
        assert!(!window.accepts(&items, &recipes, INPUT_SLOT, &stack(&items, "minecraft:diamond_sword", 2)));
        assert!(window.accepts(&items, &recipes, MATERIAL_SLOT, &stack(&items, MATERIAL, 64)));
        assert!(!window.accepts(&items, &recipes, MATERIAL_SLOT, &stack(&items, "minecraft:diamond", 1)));
    }

    #[test]
    fn opening_sends_both_slots_under_their_container_names() {
        let packets = EnchantingWindow.ui_packets(ContainerID(5), &Inventory::new(UI_SIZE));
        let names: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::InventorySlotPacket(packet) => packet.container_name_data.as_ref().map(|name| std::mem::discriminant(&name.container)),
                _ => None,
            })
            .collect();
        let expected = [ContainerEnumName::EnchantingInputContainer, ContainerEnumName::EnchantingMaterialContainer];
        assert_eq!(names, expected.iter().map(std::mem::discriminant).collect::<Vec<_>>());
    }
}
