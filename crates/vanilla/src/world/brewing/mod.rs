pub mod state;
pub mod window;

#[cfg(test)]
mod tests;

use crate::inventory::window::WindowBehaviors;
use crate::player::potion::sync::vanilla_potions;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::BlockEntityBehaviors;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Mut;
use chorus_vanilla_data::window_kind;
use state::{BREWING_STAND_ID, BrewingBehavior};
use std::sync::Arc;
use window::BrewingWindow;

pub struct BrewingPlugin;

impl Plugin for BrewingPlugin {
    fn build(&self, app: &mut App) {
        let potions = vanilla_potions();
        app.world_mut().resource_scope(|world, items: Mut<ItemRegistry>| {
            world.resource_mut::<RecipeRegistry>().load_brewing(&items, &|name| potions.meta_of(name));
        });
        app.world_mut().resource_mut::<BlockEntityBehaviors>().register(BREWING_STAND_ID, Arc::new(BrewingBehavior));
        app.world_mut().resource_mut::<WindowBehaviors>().register(window_kind::BREWING_STAND, Arc::new(BrewingWindow));
    }
}
