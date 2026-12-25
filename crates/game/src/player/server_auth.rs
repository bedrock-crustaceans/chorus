use crate::core::config::{AppConfigExt, ConfigSection};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

pub struct ServerAuthPlugin;

impl Plugin for ServerAuthPlugin {
    fn build(&self, app: &mut App) {
        app.init_config::<ServerAuthConfig>();
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ServerAuthConfig {
    pub interaction: bool,
}

impl Default for ServerAuthConfig {
    fn default() -> Self {
        Self { interaction: true }
    }
}

impl ConfigSection for ServerAuthConfig {
    const NAME: &'static str = "server_auth";
}
