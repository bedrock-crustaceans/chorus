use crate::block::component::window_component::WindowKind;
use crate::inventory::Inventory;
use crate::inventory::window::{WindowBehavior, WindowBehaviors, WindowSource};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::protocol::BedrockProtocol;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::BlockEntityKey;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_ecs::prelude::Entity;
use glam::IVec3;
use std::sync::Arc;

pub const ENCHANTING_WINDOW: ContainerID = ContainerID(5);
pub const INPUT_SLOT: usize = 0;
pub const MATERIAL_SLOT: usize = 1;
pub const MATERIAL: &str = "minecraft:lapis_lazuli";

const INPUT_OFFSET: usize = 14;
const MATERIAL_OFFSET: usize = 15;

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
    fn window_id(&self) -> ContainerID {
        ENCHANTING_WINDOW
    }

    fn container_type(&self) -> ContainerType {
        ContainerType::Enchantment
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        let (index, offset) = match container {
            ContainerEnumName::EnchantingInputContainer => (INPUT_SLOT, INPUT_OFFSET),
            ContainerEnumName::EnchantingMaterialContainer => (MATERIAL_SLOT, MATERIAL_OFFSET),
            _ => return None,
        };
        (slot == 0 || slot == offset).then_some(index)
    }

    fn accepts(&self, items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, stack: &ItemStack) -> bool {
        match slot {
            INPUT_SLOT => stack.count == 1,
            MATERIAL_SLOT => items.identifier(stack.id) == Some(MATERIAL),
            _ => false,
        }
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (INPUT_SLOT..=MATERIAL_SLOT).filter_map(|slot| slot_packet(window, inventory, slot)).collect()
    }

    fn resolve(&self, _level: &Level, _blocks: &BlockRegistry, dimension: DimensionId, position: IVec3, _viewer: Entity) -> Option<WindowSource> {
        Some(WindowSource::Scratch(BlockEntityKey::new(dimension, position)))
    }
}

pub fn register(windows: &mut WindowBehaviors) {
    windows.register(WindowKind::Enchanting, Arc::new(EnchantingWindow));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(items: &ItemRegistry, identifier: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect("item exists"),
            count,
            ..ItemStack::default()
        }
    }

    #[test]
    fn each_container_resolves_to_its_slot_by_offset_or_index() {
        let window = EnchantingWindow;
        let input = ContainerEnumName::EnchantingInputContainer;
        let material = ContainerEnumName::EnchantingMaterialContainer;
        assert_eq!(window.slot_of(&input, 14), Some(INPUT_SLOT));
        assert_eq!(window.slot_of(&input, 0), Some(INPUT_SLOT));
        assert_eq!(window.slot_of(&material, 15), Some(MATERIAL_SLOT));
        assert_eq!(window.slot_of(&material, 0), Some(MATERIAL_SLOT));
        assert_eq!(window.slot_of(&input, 15), None);
        assert_eq!(window.slot_of(&material, 14), None);
        assert_eq!(window.slot_of(&ContainerEnumName::FurnaceFuelContainer, 0), None);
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
        let packets = EnchantingWindow.slot_packets(ENCHANTING_WINDOW, &Inventory::new(2));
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
