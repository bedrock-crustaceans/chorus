use crate::core::config::ConfigSection;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct RedstoneConfig {
    pub enabled: bool,
    pub updates_per_tick: usize,
    #[serde(alias = "wire_network_limit")]
    pub wires_per_tick: usize,
}

impl Default for RedstoneConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            updates_per_tick: 4096,
            wires_per_tick: 16384,
        }
    }
}

impl ConfigSection for RedstoneConfig {
    const NAME: &'static str = "redstone";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Config;

    #[test]
    fn the_old_wire_network_limit_key_sets_the_wire_budget() {
        let config = Config::from_table(
            toml::from_str(
                "[redstone]
wire_network_limit = 512",
            )
            .unwrap(),
        );
        assert_eq!(config.try_get::<RedstoneConfig>().unwrap().wires_per_tick, 512);
    }
}
