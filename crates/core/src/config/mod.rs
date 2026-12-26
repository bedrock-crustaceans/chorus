mod app;
mod load;
mod sections;
mod values;

pub use app::{AppConfigExt, ConfigPlugin};
pub use load::ConfigError;
pub use sections::{
    BudgetConfig, DatabaseConfig, LevelConfig, NetworkChunksConfig, NetworkConfig, NetworkLimitsConfig, PacketRateConfig, PermissionConfig, PlayerPermission, PlayerPermissionDetails, ServerConfig,
    SnappyConfig, ZLibConfig,
};
pub use values::{ChunkSaving, Interval, LevelSeed, LimitAction, NetworkCompression, ThreadMode, Threads};

use bevy_ecs::prelude::Resource;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;

const CONFIG_PATH: &str = "chorus.toml";

/// A table of the config. A dotted `NAME` puts it inside another section, which leaves tables it does not know to them.
pub trait ConfigSection: Resource + Serialize + DeserializeOwned + Default {
    const NAME: &'static str;

    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct Registered {
    name: &'static str,
    value: Option<toml::Value>,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct Config {
    table: toml::Table,
    create_at: Option<PathBuf>,
    registered: Vec<Registered>,
}

impl Config {
    pub fn from_table(table: toml::Table) -> Self {
        Self { table, ..Self::default() }
    }

    pub fn with<T: ConfigSection>(mut self, section: T) -> Self {
        if let Ok(value) = toml::Value::try_from(&section) {
            insert_at(&mut self.table, T::NAME, value);
        }
        self
    }

    pub fn get<T: ConfigSection>(&self) -> T {
        self.try_get().unwrap_or_else(|err| panic!("{err}"))
    }

    pub fn try_get<T: ConfigSection>(&self) -> Result<T, ConfigError> {
        match value_at(&self.table, T::NAME) {
            None => Ok(T::default()),
            Some(raw) => own_part(raw, defaults::<T>().as_ref())
                .try_into()
                .map_err(|source| ConfigError::Section { name: T::NAME.to_owned(), source }),
        }
    }

    pub fn setup() -> Self {
        Self::open(Path::new(CONFIG_PATH)).unwrap_or_else(|err| {
            eprintln!("Failed to load the config: {err}");
            exit(1);
        })
    }

    pub fn open(path: &Path) -> Result<Self, ConfigError> {
        if path.exists() {
            load::read(path)
        } else {
            Ok(Self {
                create_at: Some(path.to_owned()),
                ..Self::default()
            })
        }
    }

    pub(crate) fn register<T: ConfigSection>(&mut self) -> Result<T, ConfigError> {
        let section = self.try_get::<T>()?;
        section.validate().map_err(|message| ConfigError::Invalid { name: T::NAME.to_owned(), message })?;
        if !self.registered.iter().any(|registered| registered.name == T::NAME) {
            self.registered.push(Registered {
                name: T::NAME,
                value: toml::Value::try_from(&section).ok(),
            });
        }

        Ok(section)
    }

    pub fn create_missing(&self) {
        let Some(path) = &self.create_at else { return };
        let mut table = self.table.clone();
        for registered in &self.registered {
            if let Some(value) = &registered.value {
                insert_at(&mut table, registered.name, value.clone());
            }
        }
        let Ok(text) = toml::to_string(&table) else { return };

        if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(path) {
            let _ = file.write_all(text.as_bytes());
        }
    }

    pub(crate) fn unregistered(&self) -> Vec<String> {
        let is_registered = |name: &str| self.registered.iter().any(|registered| registered.name == name);
        let top = self.table.keys().filter(|name| !is_registered(name)).cloned();
        let nested = self.registered.iter().flat_map(|registered| {
            let present = value_at(&self.table, registered.name).and_then(toml::Value::as_table);
            present
                .into_iter()
                .flatten()
                .filter(|(key, value)| is_nested(key, value, registered.value.as_ref()))
                .map(|(key, _)| format!("{}.{key}", registered.name))
        });
        top.chain(nested.filter(|name| !is_registered(name))).collect()
    }
}

fn value_at<'a>(table: &'a toml::Table, path: &str) -> Option<&'a toml::Value> {
    let (parent, key) = match path.rsplit_once('.') {
        Some((parent, key)) => (value_at(table, parent)?.as_table()?, key),
        None => (table, path),
    };
    parent.get(key)
}

fn defaults<T: ConfigSection>() -> Option<toml::Value> {
    toml::Value::try_from(T::default()).ok()
}

fn is_nested(key: &str, value: &toml::Value, section: Option<&toml::Value>) -> bool {
    value.is_table() && section.is_none_or(|section| section.get(key).is_none())
}

fn own_part(raw: &toml::Value, defaults: Option<&toml::Value>) -> toml::Value {
    let mut own = raw.clone();
    if let Some(table) = own.as_table_mut() {
        table.retain(|key, value| !is_nested(key, value, defaults));
    }
    own
}

fn insert_at(table: &mut toml::Table, path: &str, mut value: toml::Value) {
    let (parent, key) = match path.rsplit_once('.') {
        Some((parent_path, key)) => {
            let Some(parent) = table_at(table, parent_path) else { return };
            (parent, key)
        }
        None => (table, path),
    };
    if let (Some(old), Some(new)) = (parent.get(key).and_then(toml::Value::as_table), value.as_table_mut()) {
        for (name, kept) in old {
            if kept.is_table() && !new.contains_key(name) {
                new.insert(name.clone(), kept.clone());
            }
        }
    }
    parent.insert(key.to_owned(), value);
}

fn table_at<'a>(table: &'a mut toml::Table, path: &str) -> Option<&'a mut toml::Table> {
    path.split('.')
        .try_fold(table, |table, key| table.entry(key.to_owned()).or_insert_with(|| toml::Value::Table(toml::Table::new())).as_table_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Resource, Serialize, Deserialize, Default, PartialEq, Debug)]
    #[serde(default, deny_unknown_fields)]
    struct Example {
        enabled: bool,
        limit: u32,
    }

    impl ConfigSection for Example {
        const NAME: &'static str = "example";
    }

    fn config(text: &str) -> Config {
        Config::from_table(toml::from_str(text).unwrap())
    }

    #[test]
    fn max_batch_size_defaults_when_the_config_omits_it() {
        let config = config("[network]\nport = 25565");

        assert_eq!(config.get::<NetworkConfig>().max_batch_size, NetworkConfig::default().max_batch_size);
        assert_eq!(config.get::<NetworkConfig>().port, 25565);
    }

    #[test]
    fn max_batch_size_is_read_from_the_config() {
        assert_eq!(config("[network]\nmax_batch_size = 1048576").get::<NetworkConfig>().max_batch_size, 1048576);
    }

    #[test]
    fn the_lookahead_defaults_to_none_and_is_read_from_the_config() {
        assert_eq!(Config::default().get::<LevelConfig>().lookahead, 0);
        assert_eq!(config("[level]\nlookahead = 4").get::<LevelConfig>().lookahead, 4);
    }

    #[test]
    fn the_retention_budget_defaults_to_a_full_footprint_and_is_read_from_the_config() {
        assert_eq!(Config::default().get::<LevelConfig>().retention_budget, 8.0);
        assert_eq!(config("[level]\nretention_budget = 0.5").get::<LevelConfig>().retention_budget, 0.5);
    }

    #[test]
    fn the_tick_distance_defaults_to_four_chunks_and_is_read_from_the_config() {
        assert_eq!(Config::default().get::<LevelConfig>().tick_distance, 4);
        assert_eq!(
            config(
                "[level]
tick_distance = 2"
            )
            .get::<LevelConfig>()
            .tick_distance,
            2
        );
    }

    #[test]
    fn scheduled_ticks_per_chunk_default_to_vanilla_and_cannot_be_zero() {
        assert_eq!(Config::default().get::<LevelConfig>().scheduled_ticks_per_chunk.get(), 100);
        assert_eq!(config("[level]\nscheduled_ticks_per_chunk = 7").get::<LevelConfig>().scheduled_ticks_per_chunk.get(), 7);
        assert!(config("[level]\nscheduled_ticks_per_chunk = 0").try_get::<LevelConfig>().is_err());
    }

    #[test]
    fn the_chunk_cache_defaults_to_half_a_view_and_is_read_from_the_config() {
        assert_eq!(Config::default().get::<LevelConfig>().chunk_cache, 0.5);
        assert_eq!(config("[level]\nchunk_cache = 0").get::<LevelConfig>().chunk_cache, 0.0);
    }

    #[test]
    fn a_section_is_read_and_a_missing_one_gives_the_defaults() {
        assert_eq!(config("[example]\nenabled = true\nlimit = 3").get::<Example>(), Example { enabled: true, limit: 3 });
        assert_eq!(Config::default().get::<Example>(), Example::default());
    }

    #[test]
    fn a_bad_section_names_the_section() {
        let error = config("[example]\nlimit = \"many\"").try_get::<Example>().unwrap_err();

        assert!(error.to_string().contains("[example]"), "{error}");
    }

    #[test]
    fn unknown_keys_in_a_section_are_rejected() {
        assert!(config("[server]\nnmae = \"typo\"").try_get::<ServerConfig>().is_err());
    }

    #[test]
    fn with_replaces_a_section() {
        let config = config("[example]\nlimit = 3").with(Example { enabled: true, limit: 9 });

        assert_eq!(config.get::<Example>(), Example { enabled: true, limit: 9 });
    }

    #[test]
    fn registering_a_section_claims_its_name() {
        let mut config = config("[example]\nlimit = 3\n[netherent]\nsignaler = \"lan\"");
        config.register::<Example>().unwrap();

        assert_eq!(config.unregistered(), ["netherent"]);
    }

    #[test]
    fn registering_twice_keeps_one_entry() {
        let mut config = Config::default();
        config.register::<Example>().unwrap();
        config.register::<Example>().unwrap();

        assert_eq!(config.registered.len(), 1);
    }

    #[test]
    fn a_bad_section_fails_to_register() {
        assert!(config("[example]\nlimit = \"many\"").register::<Example>().is_err());
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("chorus_config_{}_{name}.toml", std::process::id()))
    }

    #[test]
    fn a_missing_config_is_created_with_the_registered_defaults_and_unknown_sections() {
        let path = temp_path("create");
        let _ = std::fs::remove_file(&path);
        let mut config = Config::open(&path).unwrap();
        config.register::<ServerConfig>().unwrap();
        config.register::<Example>().unwrap();
        config.table.insert("future".to_owned(), toml::Value::Table(toml::Table::new()));
        config.create_missing();

        let created: toml::Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert!(created["server"].as_table().unwrap().contains_key("max_players"));
        assert!(created.contains_key("example") && created.contains_key("future"));
        assert!(!created.contains_key("level"));
    }

    #[test]
    fn an_existing_config_is_never_overwritten() {
        let path = temp_path("keep");
        std::fs::write(&path, "[server]\nname = \"mine\"\n").unwrap();
        let mut config = Config::open(&path).unwrap();
        config.register::<ServerConfig>().unwrap();
        config.create_missing();

        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert_eq!(text, "[server]\nname = \"mine\"\n");
    }

    #[test]
    fn a_config_built_in_code_never_writes() {
        let mut config = Config::default();
        config.register::<ServerConfig>().unwrap();
        config.create_missing();

        assert!(config.create_at.is_none());
    }

    #[test]
    fn network_limits_default_when_the_config_omits_them() {
        let network = config("[network]\nport = 25565").try_get::<NetworkConfig>().unwrap();
        let limits = NetworkLimitsConfig::default();

        assert_eq!(network.limits.play, limits.play);
        assert_eq!(network.limits.max_chat_length, limits.max_chat_length);
        assert_eq!(network.limits.idle_timeout.get(), Some(std::time::Duration::from_secs(120)));
    }

    #[test]
    fn network_limits_are_read_from_the_config() {
        let network = config("[network.limits]\nmax_chat_length = 100\nidle_timeout = false\n[network.limits.play]\npackets_per_second = 50")
            .try_get::<NetworkConfig>()
            .unwrap();

        assert_eq!(network.limits.max_chat_length, 100);
        assert_eq!(network.limits.idle_timeout.get(), None);
        assert_eq!(network.limits.play.packets_per_second, 50);
        assert_eq!(network.limits.play.packet_burst, NetworkLimitsConfig::default().play.packet_burst);
    }

    #[test]
    fn configured_packet_rates_keep_the_defaults_of_other_packets() {
        let limits = config("[network.limits.packets]\nTextPacket = { per_second = 1, burst = 2 }\nInteractPacket = { per_second = 3, burst = 4 }")
            .try_get::<NetworkConfig>()
            .unwrap()
            .limits;

        assert_eq!(
            limits.packet_rate("TextPacket"),
            Some(PacketRateConfig {
                per_second: 1,
                burst: 2,
                action: Some(LimitAction::Kick)
            })
        );
        assert_eq!(
            limits.packet_rate("InteractPacket"),
            Some(PacketRateConfig {
                per_second: 3,
                burst: 4,
                action: None
            })
        );
        assert_eq!(limits.packet_rate("EmotePacket"), NetworkLimitsConfig::default().packet_rate("EmotePacket"));
        assert_eq!(limits.packet_rate("PlayerAuthInputPacket"), None);
    }

    #[test]
    fn packet_limit_actions_are_read_from_the_config() {
        let action = |text: &str, name: &str| {
            let network = config(&format!("[network.limits.packets]\n{text}")).try_get::<NetworkConfig>().unwrap();
            network.limits.packet_rate(name).unwrap().action
        };

        assert_eq!(action("AnimatePacket = { per_second = 60, burst = 300 }", "AnimatePacket"), Some(LimitAction::Ignore));
        assert_eq!(action("AnimatePacket = { per_second = 60, burst = 300, action = \"kick\" }", "AnimatePacket"), Some(LimitAction::Kick));
        assert_eq!(action("TextPacket = { per_second = 1, burst = 2, action = \"ignore\" }", "TextPacket"), Some(LimitAction::Ignore));
    }

    #[derive(Resource, Serialize, Deserialize, Default, PartialEq, Debug)]
    #[serde(default, deny_unknown_fields)]
    struct Parent {
        name: String,
    }

    impl ConfigSection for Parent {
        const NAME: &'static str = "parent";
    }

    #[derive(Resource, Serialize, Deserialize, Default, PartialEq, Debug)]
    #[serde(default, deny_unknown_fields)]
    struct Child {
        limit: u32,
    }

    impl ConfigSection for Child {
        const NAME: &'static str = "parent.child";
    }

    #[test]
    fn a_nested_section_is_read_from_the_table_inside_its_parent() {
        let config = config(
            "[parent]
name = \"p\"
[parent.child]
limit = 4",
        );

        assert_eq!(config.get::<Parent>().name, "p");
        assert_eq!(config.get::<Child>().limit, 4);
    }

    #[test]
    fn an_unclaimed_nested_section_is_reported() {
        let mut config = config(
            "[parent.child]
limit = 4",
        );
        config.register::<Parent>().unwrap();
        assert_eq!(config.unregistered(), ["parent.child"]);

        config.register::<Child>().unwrap();
        assert!(config.unregistered().is_empty());
    }

    #[test]
    fn an_unknown_key_that_is_not_a_table_is_still_refused() {
        assert!(config("[parent]\nnmae = \"p\"").try_get::<Parent>().is_err());
    }

    #[test]
    fn replacing_a_section_keeps_the_ones_inside_it() {
        let config = config("[parent]\nname = \"old\"\n[parent.child]\nlimit = 4").with(Parent { name: "new".to_owned() });

        assert_eq!(config.get::<Parent>().name, "new");
        assert_eq!(config.get::<Child>().limit, 4);
    }

    #[test]
    fn a_created_config_writes_nested_sections_inside_their_parent() {
        let path = temp_path("nested");
        let _ = std::fs::remove_file(&path);
        let mut config = Config::open(&path).unwrap();
        config.register::<Parent>().unwrap();
        config.register::<Child>().unwrap();
        config.create_missing();

        let created: toml::Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert!(created["parent"].as_table().unwrap().contains_key("name"));
        assert_eq!(created["parent"]["child"]["limit"].as_integer(), Some(0));
    }
}
