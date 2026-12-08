pub mod names;
pub mod options;
pub mod shelves;
pub mod table;
pub mod window;

use crate::inventory::window::sync::send_window_opened;
use crate::inventory::window::{WindowBehaviors, WindowStage};
use crate::loot::LootPlugin;
use crate::player::Player;
use crate::schedule::Players;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use table::{ShownOptions, refresh_enchant_options, reroll_enchant_seeds};

pub struct EnchantingPlugin;

impl Plugin for EnchantingPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<LootPlugin>() {
            app.add_plugins(LootPlugin);
        }
        window::register(&mut app.world_mut().resource_mut::<WindowBehaviors>());
        app.register_required_components::<Player, ShownOptions>()
            .add_systems(Players, (reroll_enchant_seeds, refresh_enchant_options).chain().after(send_window_opened).in_set(WindowStage::Notify));
    }
}
