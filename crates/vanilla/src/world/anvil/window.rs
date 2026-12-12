use super::rules::{AnvilContext, AnvilInputs, anvil_result};
use crate::inventory::block_window;
use crate::inventory::stack_request::{Container, SlotAddress};
use crate::inventory::window::{WindowBehavior, WindowBehaviors};
use crate::inventory::{CraftOffer, Inventory, OfferCost};
use crate::item::item_stack::ItemStack;
use crate::loot::LootTables;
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

pub const BASE_SLOT: usize = 1;
pub const MATERIAL_SLOT: usize = 2;

const INPUT_SLOTS: Range<usize> = BASE_SLOT..MATERIAL_SLOT + 1;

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
    fn container_type(&self) -> ContainerType {
        ContainerType::Anvil
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn ui_slots(&self) -> &'static [Range<usize>] {
        std::slice::from_ref(&INPUT_SLOTS)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, _stack: &ItemStack) -> bool {
        slot == BASE_SLOT || slot == MATERIAL_SLOT
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
    }

    fn ui_packets(&self, window: ContainerID, ui: &Inventory) -> Vec<BedrockProtocol> {
        (BASE_SLOT..=MATERIAL_SLOT).filter_map(|slot| slot_packet(window, ui, slot)).collect()
    }

    fn offer(&self, items: &ItemRegistry, ui: &Inventory, rename: Option<&str>, creative: bool, levels: i32) -> Option<CraftOffer> {
        let base = ui.get(BASE_SLOT).filter(|stack| !stack.is_empty())?;
        let material = ui.get(MATERIAL_SLOT).filter(|stack| !stack.is_empty());
        let context = AnvilContext {
            items,
            tables: &self.tables,
            creative,
            player_level: levels,
        };
        let outcome = anvil_result(AnvilInputs { base, material, rename }, &context)?;

        let mut consumed = vec![OfferCost {
            address: SlotAddress::new(Container::Ui, BASE_SLOT),
            stack: ItemStack {
                count: outcome.base_consume,
                ..base.clone()
            },
        }];
        if let Some(material) = material.filter(|_| outcome.material_consume > 0) {
            consumed.push(OfferCost {
                address: SlotAddress::new(Container::Ui, MATERIAL_SLOT),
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

pub fn register(windows: &mut WindowBehaviors, tables: LootTables) {
    windows.register(window_kind::ANVIL, Arc::new(AnvilWindow::new(tables)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::UI_SIZE;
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
        let mut open = Inventory::new(UI_SIZE);
        open.set(BASE_SLOT, base);
        open.set(MATERIAL_SLOT, material);
        open
    }

    #[test]
    fn the_inputs_live_in_the_ui_inventory_and_no_container_is_open() {
        let window = window();
        let owned = |slot: usize| window.ui_slots().iter().any(|range| range.contains(&slot));
        assert!(owned(1) && owned(2));
        assert!(!owned(0) && !owned(3));
        assert_eq!(window.slot_of(&ContainerEnumName::AnvilInputContainer, 1), None);
        assert_eq!(window.slot_of(&ContainerEnumName::AnvilMaterialContainer, 2), None);
    }

    #[test]
    fn both_slots_take_any_item_in_any_quantity() {
        let items = ItemRegistry::vanilla();
        let window = window();
        let recipes = RecipeRegistry::default();
        for slot in [BASE_SLOT, MATERIAL_SLOT] {
            assert!(window.accepts(&items, &recipes, slot, &stack(&items, "minecraft:stick", 64)));
        }
        assert!(!window.accepts(&items, &recipes, 3, &stack(&items, "minecraft:stick", 1)));
    }

    #[test]
    fn opening_sends_both_slots_under_their_container_names() {
        let packets = window().ui_packets(ContainerID(6), &Inventory::new(UI_SIZE));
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
        assert_eq!(
            offer.consumed.iter().map(|cost| (cost.address.slot, cost.stack.count)).collect::<Vec<_>>(),
            vec![(BASE_SLOT, 1), (MATERIAL_SLOT, 2)]
        );
        assert!(offer.consumed[0].stack.is_same(&sword) && offer.consumed[1].stack.is_same(&ingots));
        assert_eq!((offer.levels_required, offer.levels_spent), (2, 2));
        assert!(offer.charged.is_empty());
    }

    #[test]
    fn a_rename_offer_consumes_the_whole_base_stack_and_no_material() {
        let items = ItemRegistry::vanilla();
        let apples = stack(&items, "minecraft:apple", 5);
        let offer = window().offer(&items, &open(apples, ItemStack::air()), Some("Snack"), false, 10).unwrap();
        assert_eq!(offer.consumed.iter().map(|cost| (cost.address.slot, cost.stack.count)).collect::<Vec<_>>(), vec![(BASE_SLOT, 5)]);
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
