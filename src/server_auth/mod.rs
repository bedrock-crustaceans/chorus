pub mod block;
pub mod config;
pub mod interaction;
pub mod inventory;
pub mod movement;

use crate::core::config::AppConfigExt;
use bevy_app::{App, Plugin};

use config::ServerAuthConfig;

pub struct ServerAuthPlugin;

impl Plugin for ServerAuthPlugin {
    fn build(&self, app: &mut App) {
        app.init_config::<ServerAuthConfig>()
            .add_plugins((movement::MovementPlugin, interaction::InteractionPlugin, inventory::InventoryPlugin));
    }
}
