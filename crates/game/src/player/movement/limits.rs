use crate::core::config::ConfigSection;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct MovementLimitsConfig {
    pub enabled: bool,
    pub max_violations: u32,
    pub burst_blocks: f32,
}

impl Default for MovementLimitsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_violations: 20,
            burst_blocks: 10.0,
        }
    }
}

impl ConfigSection for MovementLimitsConfig {
    const NAME: &'static str = "server.movement";

    fn validate(&self) -> Result<(), String> {
        if !self.burst_blocks.is_finite() || self.burst_blocks < 0.0 {
            return Err(format!("movement.burst_blocks must be a finite number of at least 0, got {}", self.burst_blocks));
        }
        if self.max_violations == 0 {
            return Err(String::from("movement.max_violations must be at least 1"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::{Config, ServerConfig};

    fn config(text: &str) -> Config {
        Config::from_table(toml::from_str(text).unwrap())
    }

    #[test]
    fn movement_defaults_when_the_config_omits_it() {
        let config = config("[server]\nname = \"x\"\n[server.movement]\nmax_violations = 5");
        let limits = config.try_get::<MovementLimitsConfig>().unwrap();

        assert_eq!(config.try_get::<ServerConfig>().unwrap().name, "x");
        assert!(limits.enabled);
        assert_eq!(limits.max_violations, 5);
        assert_eq!(limits.burst_blocks, MovementLimitsConfig::default().burst_blocks);
    }

    #[test]
    fn movement_limits_reject_nan_negative_and_zero_violations() {
        let invalid = |limits: MovementLimitsConfig| limits.validate().is_err();

        assert!(invalid(MovementLimitsConfig {
            burst_blocks: f32::NAN,
            ..MovementLimitsConfig::default()
        }));
        assert!(invalid(MovementLimitsConfig {
            burst_blocks: -1.0,
            ..MovementLimitsConfig::default()
        }));
        assert!(invalid(MovementLimitsConfig {
            max_violations: 0,
            ..MovementLimitsConfig::default()
        }));
        assert!(MovementLimitsConfig::default().validate().is_ok());
    }

    #[test]
    fn replacing_the_server_section_keeps_the_movement_table() {
        let config = config("[server.movement]\nmax_violations = 5").with(ServerConfig::default());

        assert_eq!(config.get::<MovementLimitsConfig>().max_violations, 5);
    }
}
