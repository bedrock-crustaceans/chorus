use crate::core::config::ConfigSection;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

/// How many blocks a player may break by request: `burst` at once, refilled by `breaks_per_tick`. Breaks by the server itself are not counted.
#[derive(Resource, Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct BreakLimitsConfig {
    pub enabled: bool,
    pub breaks_per_tick: f32,
    pub burst: f32,
}

impl Default for BreakLimitsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            breaks_per_tick: 2.0,
            burst: 60.0,
        }
    }
}

impl ConfigSection for BreakLimitsConfig {
    const NAME: &'static str = "server.block_breaking";

    fn validate(&self) -> Result<(), String> {
        if !self.breaks_per_tick.is_finite() || self.breaks_per_tick <= 0.0 {
            return Err(format!("block_breaking.breaks_per_tick must be a finite number above 0, got {}", self.breaks_per_tick));
        }
        if !self.burst.is_finite() || self.burst < 1.0 {
            return Err(format!("block_breaking.burst must be a finite number of at least 1, got {}", self.burst));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BreakBudget {
    spent: f32,
}

impl BreakBudget {
    pub fn refill(&mut self, limits: &BreakLimitsConfig) {
        self.spent = (self.spent - limits.breaks_per_tick).max(0.0);
    }

    pub fn spend(&mut self, limits: &BreakLimitsConfig) -> bool {
        if !limits.enabled {
            return true;
        }
        let allowed = self.spent + 1.0 <= limits.burst;
        if allowed {
            self.spent += 1.0;
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Config;

    #[test]
    fn the_break_limits_come_from_the_server_section() {
        let config = Config::from_table(toml::from_str("[server]\nname = \"x\"\n[server.block_breaking]\nburst = 5.0").unwrap());
        let limits = config.try_get::<BreakLimitsConfig>().unwrap();
        assert_eq!((limits.enabled, limits.breaks_per_tick, limits.burst), (true, 2.0, 5.0));
    }

    #[test]
    fn break_limits_that_would_stop_all_breaking_are_refused() {
        let valid = |breaks_per_tick, burst| {
            BreakLimitsConfig {
                enabled: true,
                breaks_per_tick,
                burst,
            }
            .validate()
            .is_ok()
        };
        assert!(BreakLimitsConfig::default().validate().is_ok());
        assert!(!valid(0.0, 10.0));
        assert!(!valid(f32::NAN, 10.0));
        assert!(!valid(1.0, 0.5));
        assert!(!valid(1.0, f32::INFINITY));
    }
}
