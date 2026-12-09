use crate::brewing::BrewingTable;
use crate::item_registry::ItemRegistry;
use crate::item_stack::ItemStack;
use crate::recipe::{self, Recipe};
use crate::smelting::SmeltingTable;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::V2259 as BedrockProtocol;
use bevy_ecs::prelude::{Commands, Res, Resource};
use tracing::{info, warn};

const RECIPES: &str = include_str!("../resources/recipes.json");
const SMELTING: &str = include_str!("../resources/smelting.json");
const BREWING: &str = include_str!("../resources/brewing.json");

#[derive(Resource, Default)]
pub struct RecipeRegistry {
    recipes: Vec<Recipe>,
    smelting: SmeltingTable,
    brewing: BrewingTable,
}

impl RecipeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn vanilla(items: &ItemRegistry) -> Self {
        let mut registry = Self::new();
        registry.load_vanilla(items);
        registry
    }

    pub fn load_vanilla(&mut self, items: &ItemRegistry) {
        self.load_recipes(items);
        self.load_smelting(items);
        info!("registered {} recipes", self.recipes.len());
    }

    pub fn init(mut commands: Commands, items: Res<ItemRegistry>) {
        commands.insert_resource(Self::vanilla(&items));
    }

    fn load_smelting(&mut self, items: &ItemRegistry) {
        let resolve = |name: &str| items.get(name);
        let output = |id: i16, count: u16| ItemStack {
            id,
            count,
            meta: 0,
            block_runtime_id: items.block_runtime_id(id).unwrap_or(0),
            data: None,
        };

        match SmeltingTable::parse(SMELTING, &resolve, &output) {
            Ok((table, skipped)) => {
                if skipped > 0 {
                    warn!("skipped {} smelting entries that use unknown items", skipped);
                }
                self.smelting = table;
            }
            Err(err) => warn!("failed to read the smelting table: {}", err),
        }
    }

    pub fn load_brewing(&mut self, items: &ItemRegistry, potion: &dyn Fn(&str) -> Option<u32>) {
        match BrewingTable::parse(BREWING, &|name| items.get(name), potion) {
            Ok((table, skipped)) => {
                if skipped > 0 {
                    warn!("skipped {} brewing entries that use unknown items", skipped);
                }
                self.brewing = table;
            }
            Err(err) => warn!("failed to read the brewing table: {}", err),
        }
    }

    fn load_recipes(&mut self, items: &ItemRegistry) {
        let item = |name: &str| items.get(name);
        let tag = |name: &str| items.tag_items(name).map(Box::from);
        let output = |id: i16, count: u16, meta: u32| ItemStack {
            id,
            count,
            meta,
            block_runtime_id: if meta == 0 { items.block_runtime_id(id).unwrap_or(0) } else { 0 },
            data: None,
        };
        let context = recipe::RecipeContext {
            item: &item,
            tag: &tag,
            output: &output,
        };

        match recipe::parse_recipes(RECIPES, &context) {
            Ok((recipes, skipped)) => {
                if skipped > 0 {
                    warn!("skipped {} recipes that use unknown items", skipped);
                }
                self.recipes = recipes;
            }
            Err(err) => warn!("failed to read the recipes: {}", err),
        }
    }

    pub fn smelting(&self) -> &SmeltingTable {
        &self.smelting
    }

    pub fn brewing(&self) -> &BrewingTable {
        &self.brewing
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn recipe(&self, network_id: u32) -> Option<&Recipe> {
        self.recipes.get(network_id.checked_sub(1)? as usize)
    }

    pub fn recipe_unique_ids(&self) -> Vec<String> {
        self.recipes.iter().map(Recipe::unique_id).collect()
    }

    pub fn is_smeltable(&self, items: &ItemRegistry, identifier: &str) -> bool {
        items.get(identifier).is_some_and(|id| self.smelting.recipe(id).is_some())
    }

    pub fn is_fuel(&self, items: &ItemRegistry, identifier: &str) -> bool {
        items.get(identifier).is_some_and(|id| self.smelting.fuel(id).is_some())
    }

    pub fn smelting_experience(&self, items: &ItemRegistry, identifier: &str) -> f32 {
        items.get(identifier).map_or(0.0, |id| self.smelting.experience(id))
    }

    pub fn to_crafting_packet(&self, items: &ItemRegistry) -> <BedrockProtocol as ProtoVersionPackets>::CraftingDataPacket {
        recipe::crafting_packet(&self.recipes, &|id| items.identifier(id).map(str::to_string), &self.brewing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedrock::protocol::v2168::types::UnlockingContext;
    use std::collections::HashSet;

    const VANILLA_FURNACE_INPUTS: usize = 163;

    fn registries() -> (ItemRegistry, RecipeRegistry) {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        (items, recipes)
    }

    #[test]
    fn every_recipe_loads_with_registered_items() {
        let (items, registry) = registries();
        let expected = RECIPES.lines().filter(|line| line.contains("\"type\"")).count();
        assert_eq!(registry.recipes().len(), expected);

        let ids: HashSet<i16> = items.items().iter().map(|item| item.runtime_id).collect();
        for (index, recipe) in registry.recipes().iter().enumerate() {
            assert_eq!(recipe.network_id as usize, index + 1);
            assert!(ids.contains(&recipe.output.id));
            assert!(recipe.output.count > 0);
            assert_eq!(registry.recipe(recipe.network_id).map(|found| found.network_id), Some(recipe.network_id));
        }
        assert!(registry.recipe(0).is_none());

        let packet = registry.to_crafting_packet(&items);
        assert_eq!(packet.shaped_recipes.len() + packet.shapeless_recipes.len(), expected);
        let requirements = packet
            .shaped_recipes
            .iter()
            .map(|recipe| &recipe.unlocking_requirement)
            .chain(packet.shapeless_recipes.iter().map(|recipe| &recipe.unlocking_requirement));
        for requirement in requirements {
            assert!(matches!(requirement, Some(requirement) if matches!(requirement.context, UnlockingContext::None)));
        }
    }

    #[test]
    fn crafting_a_table_needs_four_planks() {
        let (items, registry) = registries();
        let planks = items.get("minecraft:oak_planks").unwrap();
        let table = items.get("minecraft:crafting_table").unwrap();
        let recipe = registry.recipes().iter().find(|recipe| recipe.output.id == table).unwrap();
        assert_ne!(recipe.output.block_runtime_id, 0);

        let mut grid = vec![ItemStack::air(); recipe::GRID_SIZE];
        for slot in [0, 1, 3, 4] {
            grid[slot] = ItemStack {
                id: planks,
                count: 1,
                ..ItemStack::default()
            };
        }
        assert!(recipe.matches(&grid));
        grid[4] = ItemStack::air();
        assert!(!recipe.matches(&grid));
    }

    #[test]
    fn mixed_planks_craft_sticks_through_the_planks_tag() {
        let (items, registry) = registries();
        let id = |name: &str| items.get(name).unwrap();
        assert!(items.has_tag(id("minecraft:spruce_planks"), "minecraft:planks"));
        assert!(!items.has_tag(id("minecraft:stone"), "minecraft:planks"));

        let plank = |name: &str| ItemStack {
            id: id(name),
            count: 1,
            ..ItemStack::default()
        };
        let mut grid = vec![ItemStack::air(); recipe::GRID_SIZE];
        grid[1] = plank("minecraft:oak_planks");
        grid[4] = plank("minecraft:spruce_planks");
        let stick = id("minecraft:stick");
        assert!(registry.recipes().iter().any(|recipe| recipe.output.id == stick && recipe.output.count == 4 && recipe.matches(&grid)));
        grid[4] = ItemStack {
            id: id("minecraft:stone"),
            count: 1,
            ..ItemStack::default()
        };
        assert!(!registry.recipes().iter().any(|recipe| recipe.output.id == stick && recipe.matches(&grid)));
    }

    #[test]
    fn every_smelting_entry_loads_with_registered_items() {
        let (items, registry) = registries();
        let recipes = SMELTING.lines().filter(|line| line.contains("\"group\"")).count();
        let fuels = SMELTING.lines().filter(|line| line.contains("\"ticks\"")).count();
        assert_eq!(registry.smelting().recipe_count(), recipes);
        assert_eq!(registry.smelting().fuel_count(), fuels);
        assert_eq!(recipes, VANILLA_FURNACE_INPUTS);

        let id = |name: &str| items.get(name).unwrap();
        let glass = registry.smelting().recipe(id("minecraft:sand")).unwrap();
        assert_eq!(glass.output.id, id("minecraft:glass"));
        assert_ne!(glass.output.block_runtime_id, 0);
        assert_eq!(registry.smelting().fuel(id("minecraft:coal")).map(|fuel| fuel.ticks), Some(1600));
        assert_eq!(registry.smelting().experience(id("minecraft:iron_ingot")), 0.7);
        assert_eq!(registry.smelting().experience(id("minecraft:glass")), 0.1);
        assert_eq!(
            registry.smelting().fuel(id("minecraft:lava_bucket")).and_then(|fuel| fuel.remainder.as_ref()).map(|stack| stack.id),
            Some(id("minecraft:bucket"))
        );
        assert!(registry.smelting().fuel(id("minecraft:stone")).is_none());
    }
}
