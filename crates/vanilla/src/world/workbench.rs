use crate::inventory::block_window;
use crate::inventory::window::{WindowBehavior, WindowBehaviors};
use crate::inventory::{Inventory, UI_LARGE_GRID};
use crate::item::item_stack::ItemStack;
use crate::protocol::BedrockProtocol;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Entity, World};
use chorus_vanilla_data::window_kind;
use std::ops::Range;
use std::sync::Arc;

pub struct WorkbenchWindow;

impl WindowBehavior for WorkbenchWindow {
    fn container_type(&self) -> ContainerType {
        ContainerType::Workbench
    }

    fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
        None
    }

    fn ui_slots(&self) -> &'static [Range<usize>] {
        std::slice::from_ref(&UI_LARGE_GRID)
    }

    fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, slot: usize, _stack: &ItemStack) -> bool {
        UI_LARGE_GRID.contains(&slot)
    }

    fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
        Vec::new()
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

pub struct WorkbenchPlugin;

impl Plugin for WorkbenchPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().resource_mut::<WindowBehaviors>().register(window_kind::CRAFTING_TABLE, Arc::new(WorkbenchWindow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::window_component::WindowComponent;
    use crate::registry::block_registry::BlockRegistry;

    #[test]
    fn the_crafting_table_block_names_the_workbench_window() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let table = blocks.get_block_id("minecraft:crafting_table").unwrap();
        assert_eq!(blocks.component::<WindowComponent>(table).map(|component| component.window.clone()), Some(window_kind::CRAFTING_TABLE));
    }

    #[test]
    fn the_plugin_registers_a_window_over_the_large_grid_without_storage() {
        let mut app = App::new();
        app.init_resource::<WindowBehaviors>().add_plugins(WorkbenchPlugin);
        let windows = app.world().resource::<WindowBehaviors>();
        let behavior = windows.get(&window_kind::CRAFTING_TABLE).unwrap();
        assert!(matches!(behavior.container_type(), ContainerType::Workbench));
        assert!(behavior.large_grid());
        assert_eq!(behavior.ui_slots(), [UI_LARGE_GRID]);
        assert_eq!(behavior.inventory(app.world(), Entity::PLACEHOLDER).map(|inventory| inventory.size()), Some(0));
    }

    #[test]
    fn only_the_grid_slots_take_items() {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::default();
        let stack = ItemStack::air();
        assert!(UI_LARGE_GRID.clone().all(|slot| WorkbenchWindow.accepts(&items, &recipes, slot, &stack)));
        assert!(!WorkbenchWindow.accepts(&items, &recipes, UI_LARGE_GRID.end, &stack));
        assert!(!WorkbenchWindow.accepts(&items, &recipes, 14, &stack));
    }
}
