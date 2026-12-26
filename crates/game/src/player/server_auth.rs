use crate::core::config::{AppConfigExt, ConfigSection};
use crate::interaction::AttackRules;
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
    pub max_rewind_ticks: u32,
    pub strict_aim: bool,
    pub strict_aim_margin: f32,
}

impl Default for ServerAuthConfig {
    fn default() -> Self {
        Self {
            interaction: true,
            max_rewind_ticks: 8,
            strict_aim: false,
            strict_aim_margin: 0.5,
        }
    }
}

impl ServerAuthConfig {
    pub fn attack_rules(&self, rules: AttackRules) -> AttackRules {
        if !self.strict_aim {
            return rules;
        }
        AttackRules {
            ray_margin: self.strict_aim_margin.max(0.0),
            min_view_alignment: None,
            ..rules
        }
    }
}

impl ConfigSection for ServerAuthConfig {
    const NAME: &'static str = "server_auth";
}
