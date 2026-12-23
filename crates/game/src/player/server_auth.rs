use crate::core::config::{AppConfigExt, ConfigSection};
use crate::player::movement::policy::CorrectionPolicy;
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
    pub movement: MovementConfig,
    pub interaction: bool,
}

impl Default for ServerAuthConfig {
    fn default() -> Self {
        Self {
            movement: MovementConfig::default(),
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
    pub position_threshold_sq: f32,
    pub rewind_history_size: i32,
    pub min_correction_delay_ticks: u32,
    pub max_divergence_ticks: u8,
    pub accept_client_position: bool,
    pub max_input_burst_ticks: u32,
    pub teleport_timeout_ticks: u32,
    pub silent_input_grace_ticks: u32,
}

impl Default for MovementConfig {
    fn default() -> Self {
        Self {
            mode: MovementMode::Vanilla,
            position_threshold_sq: 0.5,
            rewind_history_size: 40,
            min_correction_delay_ticks: 5,
            max_divergence_ticks: 10,
            accept_client_position: true,
            max_input_burst_ticks: 10,
            teleport_timeout_ticks: 600,
            silent_input_grace_ticks: 40,
        }
    }
}

impl MovementConfig {
    pub fn correction_policy(&self) -> CorrectionPolicy {
        CorrectionPolicy {
            threshold_sq: self.position_threshold_sq,
            min_delay: u64::from(self.min_correction_delay_ticks),
            max_divergence: self.max_divergence_ticks,
            strict: !self.accept_client_position,
        }
    }

    pub fn rewind_history_size(&self) -> i32 {
        if self.mode == MovementMode::Off { 0 } else { self.rewind_history_size }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MovementMode {
    Off,
    #[default]
    Vanilla,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_position_threshold_is_half_a_squared_block() {
        assert_eq!(MovementConfig::default().correction_policy().threshold_sq, 0.5);
    }

    #[test]
    fn the_default_policy_persuades_by_a_hundredth_of_the_threshold() {
        let policy = MovementConfig::default().correction_policy();
        assert_eq!(policy.persuasion(), 0.005);
        assert_eq!(policy.acceptance_sq(), 0.005 * 0.005);
    }
}
