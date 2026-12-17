pub mod state;
pub mod window;

#[cfg(test)]
mod tests;

use crate::block::component::brewing_stand_component::BrewingStandComponent;
use crate::inventory::block_window;
use crate::inventory::container::Container;
use crate::inventory::window::WindowBehaviors;
use crate::level::block_entity::{BlockEntityPlugin, BlockEntityTickPlugin};
use crate::player::potion::sync::vanilla_potions;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::schedule::Players;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{IntoScheduleConfigs, Mut};
use chorus_vanilla_data::window_kind;
use state::{Brewing, brew, load_stand_slots};
use std::sync::Arc;
use window::BrewingWindow;

pub struct BrewingPlugin;

impl Plugin for BrewingPlugin {
    fn build(&self, app: &mut App) {
        let potions = vanilla_potions();
        app.world_mut().resource_scope(|world, items: Mut<ItemRegistry>| {
            world.resource_mut::<RecipeRegistry>().load_brewing(&items, &|name| potions.meta_of(name));
        });
        app.add_plugins((
            BlockEntityPlugin::<BrewingStandComponent, Brewing>::new(Brewing::load, Brewing::save),
            BlockEntityPlugin::<BrewingStandComponent, Container>::new(load_stand_slots, Container::save),
            BlockEntityTickPlugin::<Brewing>::new(brew),
        ))
        .add_systems(Players, block_window::refresh_progress::<Brewing>.after(block_window::refresh_container_windows));
        app.world_mut().resource_mut::<WindowBehaviors>().register(window_kind::BREWING_STAND, Arc::new(BrewingWindow));
    }
}
