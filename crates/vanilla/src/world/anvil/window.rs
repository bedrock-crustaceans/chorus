use super::rules::{AnvilContext, AnvilInputs, anvil_result};
use crate::block::component::window_component::WindowKind;
use crate::inventory::window::{WindowBehavior, WindowBehaviors, WindowSource};
use crate::inventory::{CraftOffer, Inventory, OfferCost};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::loot::LootTables;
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

pub const ANVIL_WINDOW: ContainerID = ContainerID(6);
pub const BASE_SLOT: usize = 0;
pub const MATERIAL_SLOT: usize = 1;

const BASE_OFFSET: usize = 1;
const MATERIAL_OFFSET: usize = 2;

fn slot_container(slot: usize) -> Option<ContainerEnumName> {
    match slot {
        BASE_SLOT => Some(ContainerEnumName::AnvilInputContainer),
        MATERIAL_SLOT => Some(ContainerEnumName::AnvilMaterialContainer),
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

pub struct AnvilWindow {
    tables: LootTables,
}

impl AnvilWindow {
    pub fn new(tables: LootTables) -> Self {
        Self { tables }
    }
}

impl WindowBehavior for AnvilWindow {
    fn window_id(&self) -> ContainerID {
        ANVIL_WINDOW
    }

    fn container_type(&self) -> ContainerType {
        ContainerType::Anvil
    }

    fn slot_of(&self, container: &ContainerEnumName, slot: usize) -> Option<usize> {
        let (index, offset) = match container {
            ContainerEnumName::AnvilInputContainer => (BASE_SLOT, BASE_OFFSET),
            ContainerEnumName::AnvilMaterialContainer => (MATERIAL_SLOT, MATERIAL_OFFSET),
            _ => return None,
        };
        (slot == 0 || slot == offset).then_some(index)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, _stack: &ItemStack) -> bool {
        slot == BASE_SLOT || slot == MATERIAL_SLOT
    }

    fn slot_packets(&self, window: ContainerID, inventory: &Inventory) -> Vec<BedrockProtocol> {
        (BASE_SLOT..=MATERIAL_SLOT).filter_map(|slot| slot_packet(window, inventory, slot)).collect()
    }

    fn offer(&self, items: &ItemRegistry, open: &Inventory, rename: Option<&str>, creative: bool, levels: i32) -> Option<CraftOffer> {
        let base = open.get(BASE_SLOT).filter(|stack| !stack.is_empty())?;
        let material = open.get(MATERIAL_SLOT).filter(|stack| !stack.is_empty());
        let context = AnvilContext {
            items,
            tables: &self.tables,
            creative,
            player_level: levels,
        };
        let outcome = anvil_result(AnvilInputs { base, material, rename }, &context)?;

        let mut consumed = vec![OfferCost {
            slot: BASE_SLOT,
            stack: ItemStack { count: outcome.base_consume, ..base.clone() },
        }];
        if let Some(material) = material.filter(|_| outcome.material_consume > 0) {
            consumed.push(OfferCost {
                slot: MATERIAL_SLOT,
                stack: ItemStack {
                    count: outcome.material_consume,
                    ..material.clone()
                },
            });
        }
        Some(CraftOffer {
            output: outcome.output,
            consumed,
            charged: Vec::new(),
            levels_required: outcome.total_cost,
            levels_spent: outcome.total_cost,
        })
    }

    fn resolve(&self, _level: &Level, _blocks: &BlockRegistry, dimension: DimensionId, position: IVec3, _viewer: Entity) -> Option<WindowSource> {
        Some(WindowSource::Scratch(BlockEntityKey::new(dimension, position)))
    }
}

pub fn register(windows: &mut WindowBehaviors, tables: LootTables) {
    windows.register(WindowKind::Anvil, Arc::new(AnvilWindow::new(tables)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loot::vanilla::vanilla_loot_tables;

    fn window() -> AnvilWindow {
        AnvilWindow::new(vanilla_loot_tables())
    }

    fn stack(items: &ItemRegistry, identifier: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect("item exists"),
            count,
            ..ItemStack::default()
        }
    }

    fn open(base: ItemStack, material: ItemStack) -> Inventory {
        let mut open = Inventory::new(2);
        open.set(BASE_SLOT, base);
        open.set(MATERIAL_SLOT, material);
        open
    }

    #[test]
    fn each_container_resolves_to_its_slot_by_offset_or_index() {
        let window = window();
        let base = ContainerEnumName::AnvilInputContainer;
        let material = ContainerEnumName::AnvilMaterialContainer;
        assert_eq!(window.slot_of(&base, 1), Some(BASE_SLOT));
        assert_eq!(window.slot_of(&base, 0), Some(BASE_SLOT));
        assert_eq!(window.slot_of(&material, 2), Some(MATERIAL_SLOT));
        assert_eq!(window.slot_of(&material, 0), Some(MATERIAL_SLOT));
        assert_eq!(window.slot_of(&base, 2), None);
        assert_eq!(window.slot_of(&material, 1), None);
        assert_eq!(window.slot_of(&ContainerEnumName::AnvilResultPreviewContainer, 0), None);
        assert_eq!(window.slot_of(&ContainerEnumName::FurnaceFuelContainer, 0), None);
    }

    #[test]
    fn both_slots_take_any_item_in_any_quantity() {
        let items = ItemRegistry::vanilla();
        let window = window();
        let recipes = RecipeRegistry::default();
        for slot in [BASE_SLOT, MATERIAL_SLOT] {
            assert!(window.accepts(&items, &recipes, slot, &stack(&items, "minecraft:stick", 64)));
        }
        assert!(!window.accepts(&items, &recipes, 2, &stack(&items, "minecraft:stick", 1)));
    }

    #[test]
    fn opening_sends_both_slots_under_their_container_names() {
        let packets = window().slot_packets(ANVIL_WINDOW, &Inventory::new(2));
        let names: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::InventorySlotPacket(packet) => packet.container_name_data.as_ref().map(|name| std::mem::discriminant(&name.container)),
                _ => None,
            })
            .collect();
        let expected = [ContainerEnumName::AnvilInputContainer, ContainerEnumName::AnvilMaterialContainer];
        assert_eq!(names, expected.iter().map(std::mem::discriminant).collect::<Vec<_>>());
    }

    #[test]
    fn a_repair_offer_consumes_the_base_and_exactly_the_needed_material() {
        let items = ItemRegistry::vanilla();
        let mut sword = stack(&items, "minecraft:iron_sword", 1);
        sword.edit_data(|data| data.damage = 100);
        let ingots = stack(&items, "minecraft:iron_ingot", 3);
        let offer = window().offer(&items, &open(sword.clone(), ingots.clone()), None, false, 10).unwrap();
        assert_eq!(offer.output.damage(), 0);
        assert_eq!(offer.consumed.iter().map(|cost| (cost.slot, cost.stack.count)).collect::<Vec<_>>(), vec![(BASE_SLOT, 1), (MATERIAL_SLOT, 2)]);
        assert!(offer.consumed[0].stack.is_same(&sword) && offer.consumed[1].stack.is_same(&ingots));
        assert_eq!((offer.levels_required, offer.levels_spent), (2, 2));
        assert!(offer.charged.is_empty());
    }

    #[test]
    fn a_rename_offer_consumes_the_whole_base_stack_and_no_material() {
        let items = ItemRegistry::vanilla();
        let apples = stack(&items, "minecraft:apple", 5);
        let offer = window().offer(&items, &open(apples, ItemStack::air()), Some("Snack"), false, 10).unwrap();
        assert_eq!(offer.consumed.iter().map(|cost| (cost.slot, cost.stack.count)).collect::<Vec<_>>(), vec![(BASE_SLOT, 5)]);
        assert_eq!((offer.output.count, offer.levels_spent), (5, 1));
    }

    #[test]
    fn an_offer_needs_a_base_a_change_and_enough_levels() {
        let items = ItemRegistry::vanilla();
        let window = window();
        let apples = stack(&items, "minecraft:apple", 1);
        assert!(window.offer(&items, &open(ItemStack::air(), apples.clone()), Some("Snack"), false, 10).is_none());
        assert!(window.offer(&items, &open(apples.clone(), ItemStack::air()), None, false, 10).is_none());
        assert!(window.offer(&items, &open(apples.clone(), ItemStack::air()), Some("Snack"), false, 0).is_none());
        assert_eq!(window.offer(&items, &open(apples, ItemStack::air()), Some("Snack"), true, 0).unwrap().levels_spent, 0);
    }
}
