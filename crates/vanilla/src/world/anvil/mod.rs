pub mod damage;
pub mod rules;
pub mod window;

#[cfg(test)]
mod tests;

use crate::inventory::window::{WindowBehaviors, WindowStage};
use crate::loot::{LootPlugin, LootTables};
use crate::schedule::Players;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;

pub struct AnvilPlugin;

impl Plugin for AnvilPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<LootPlugin>() {
            app.add_plugins(LootPlugin);
        }
        let tables = app.world().resource::<LootTables>().clone();
        window::register(&mut app.world_mut().resource_mut::<WindowBehaviors>(), tables);
        app.add_systems(Players, damage::wear_anvils.in_set(WindowStage::Update));
    }
}
