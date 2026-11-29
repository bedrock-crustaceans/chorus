use crate::core::config::ConfigSection;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ServerAuthConfig {
    pub movement: MovementConfig,
    pub inventory: bool,
    pub interaction: bool,
}

impl Default for ServerAuthConfig {
    fn default() -> Self {
        Self {
            movement: MovementConfig::default(),
            inventory: true,
            interaction: true,
        }
    }
}

impl ConfigSection for ServerAuthConfig {
    const NAME: &'static str = "server_auth";
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct MovementConfig {
    pub mode: MovementMode,
    pub correction_threshold: f32,
    pub rewind_history_size: i32,
    pub min_correction_delay_ticks: u32,
    pub accept_client_position: bool,
    pub position_acceptance_threshold: f32,
    pub max_input_burst_ticks: u32,
}

impl Default for MovementConfig {
    fn default() -> Self {
        Self {
            mode: MovementMode::Off,
            correction_threshold: 0.5,
            rewind_history_size: 40,
            min_correction_delay_ticks: 5,
            accept_client_position: true,
            position_acceptance_threshold: 0.05,
            max_input_burst_ticks: 10,
        }
    }
}

impl MovementConfig {
    pub fn rewind_history_size(&self) -> i32 {
        if self.mode == MovementMode::Off { 0 } else { self.rewind_history_size }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MovementMode {
    #[default]
    Off,
    Vanilla,
}
