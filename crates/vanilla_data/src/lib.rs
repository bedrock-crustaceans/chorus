use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Commands;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::client_definition::decode_client_definitions;
use chorus_item::item_registry::ItemRegistry;
use chorus_item::recipe_registry::RecipeRegistry;

pub mod block_id;
pub mod blocks;
pub mod connection;
pub mod orientation;
pub mod permutation_tables;
pub mod placement;
pub mod shape;
pub mod signal;
pub mod stacking;
pub mod support_kind;
pub mod survival;
pub mod tick;
pub mod window_kind;

pub use blocks::DEFINITIONS;

pub const BLOCK_DEFINITIONS: &[u8] = include_bytes!("../resources/block_definitions.nbt");

pub const ACTOR_IDENTIFIERS: &[u8] = include_bytes!("../resources/entity_identifiers.nbt");

pub trait VanillaBlocks {
    fn vanilla() -> Self;

    fn load_vanilla(&mut self);

    fn init(commands: Commands);
}

impl VanillaBlocks for BlockRegistry {
    fn vanilla() -> Self {
        let mut registry = Self::new();
        registry.load_vanilla();
        registry
    }

    #[tracing::instrument(name = "registry", skip_all)]
    fn load_vanilla(&mut self) {
        self.register_all(DEFINITIONS.iter().copied());
        for definition in decode_client_definitions(BLOCK_DEFINITIONS) {
            self.register_client_definition(definition);
        }
    }

    fn init(mut commands: Commands) {
        commands.insert_resource(Self::vanilla());
    }
}

pub struct VanillaBlocksPlugin;

impl Plugin for VanillaBlocksPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_init::<BlockRegistry>().load_vanilla();
    }
}

pub struct VanillaItemsPlugin;

impl Plugin for VanillaItemsPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_init::<ItemRegistry>().load_vanilla();
        let recipes = RecipeRegistry::vanilla(app.world().resource::<ItemRegistry>());
        app.insert_resource(recipes);
    }
}
