use crate::core::config::ConfigSection;
use crate::player::movement::policy::CorrectionPolicy;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct MovementConfig {
    pub authoritative: bool,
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
            authoritative: true,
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
        if self.authoritative { self.rewind_history_size } else { 0 }
    }
}

impl ConfigSection for MovementConfig {
    const NAME: &'static str = "server.movement";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Config;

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

    #[test]
    fn movement_is_server_authoritative_unless_the_config_turns_it_off() {
        let read = |text: &str| Config::from_table(toml::from_str(text).unwrap()).try_get::<MovementConfig>();
        assert!(read("").unwrap().authoritative);
        assert!(read("[server.movement]\nrewind_history_size = 20").unwrap().authoritative);
        assert!(!read("[server.movement]\nauthoritative = false").unwrap().authoritative);
        let removed = read("[server.movement]\nburst_blocks = 32.0").unwrap_err();
        assert!(removed.to_string().contains("server.movement"), "{removed}");
    }
}
