use super::ConfigSection;
use super::values::{ChunkSaving, Interval, LevelSeed, LimitAction, NetworkCompression, Threads};
use crate::permission::PermissionLevel;
use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::time::Duration;

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct PermissionConfig {
    pub default: PermissionLevel,
    pub players: std::collections::BTreeMap<String, PlayerPermission>,
    pub groups: std::collections::BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum PlayerPermission {
    Level(PermissionLevel),
    Detailed(PlayerPermissionDetails),
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct PlayerPermissionDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<PermissionLevel>,
    pub groups: Vec<String>,
    pub nodes: Vec<String>,
}

impl PlayerPermission {
    pub fn level(&self) -> Option<PermissionLevel> {
        match self {
            Self::Level(level) => Some(*level),
            Self::Detailed(details) => details.level,
        }
    }

    pub fn subject(&self) -> Option<crate::permission_nodes::Subject> {
        match self {
            Self::Level(_) => None,
            Self::Detailed(details) => Some(crate::permission_nodes::Subject {
                nodes: details.nodes.clone(),
                groups: details.groups.clone(),
            }),
        }
    }
}

impl Default for PermissionConfig {
    fn default() -> Self {
        Self {
            default: PermissionLevel::Member,
            players: Default::default(),
            groups: Default::default(),
        }
    }
}

impl PermissionConfig {
    pub fn level_of(&self, name: &str, xuid: &str) -> PermissionLevel {
        self.players
            .iter()
            .filter(|(player, _)| player.eq_ignore_ascii_case(name) || (!xuid.is_empty() && *player == xuid))
            .filter_map(|(_, permission)| permission.level())
            .max()
            .unwrap_or(self.default)
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub name: String,
    pub description: String,
    pub max_players: i32,
    pub authentication: bool,
    pub threads: Threads,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            name: String::from("Chorus"),
            description: String::from("bedrock-crustaceans.org"),
            max_players: 20,
            authentication: true,
            threads: Threads::default(),
        }
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    pub ip: String,
    pub port: u16,
    pub max_batch_size: usize,
    pub compression: NetworkCompression,
    pub zlib: ZLibConfig,
    pub snappy: SnappyConfig,
    pub chunks: NetworkChunksConfig,
    pub limits: NetworkLimitsConfig,
    pub movement_deltas: bool,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            ip: String::from("0.0.0.0"),
            port: 19132,
            max_batch_size: 16 * 1024 * 1024,
            compression: NetworkCompression::Zlib,
            zlib: ZLibConfig::default(),
            snappy: SnappyConfig::default(),
            chunks: NetworkChunksConfig::default(),
            limits: NetworkLimitsConfig::default(),
            movement_deltas: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct BudgetConfig {
    pub packets_per_second: u32,
    pub packet_burst: u32,
    pub bytes_per_second: u32,
    pub byte_burst: u32,
}

impl BudgetConfig {
    pub const fn new(packets_per_second: u32, packet_burst: u32, bytes_per_second: u32, byte_burst: u32) -> Self {
        Self {
            packets_per_second,
            packet_burst,
            bytes_per_second,
            byte_burst,
        }
    }
}

impl Default for BudgetConfig {
    fn default() -> Self {
        NetworkLimitsConfig::default().play
    }
}

/// How often one packet type may arrive. A burst of 0 is unlimited.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PacketRateConfig {
    pub per_second: u32,
    pub burst: u32,
    /// Left out, the packet type keeps its default action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<LimitAction>,
}

const PACKET_RATES: [(&str, PacketRateConfig); 11] = {
    const fn rate(per_second: u32, burst: u32, action: LimitAction) -> PacketRateConfig {
        PacketRateConfig {
            per_second,
            burst,
            action: Some(action),
        }
    }
    use LimitAction::{Ignore, Kick};
    [
        ("AnimatePacket", rate(200, 600, Ignore)),
        ("BlockActorDataPacket", rate(10, 40, Kick)),
        ("CommandRequestPacket", rate(10, 40, Kick)),
        ("EmoteListPacket", rate(2, 20, Kick)),
        ("EmotePacket", rate(5, 20, Kick)),
        ("ItemStackRequestPacket", rate(60, 300, Kick)),
        ("ModalFormResponsePacket", rate(20, 60, Kick)),
        ("PlayerSkinPacket", rate(1, 10, Kick)),
        ("RequestChunkRadiusPacket", rate(5, 30, Kick)),
        ("ServerSettingsRequestPacket", rate(5, 20, Kick)),
        ("TextPacket", rate(10, 40, Kick)),
    ]
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkLimitsConfig {
    pub login: BudgetConfig,
    pub setup: BudgetConfig,
    pub play: BudgetConfig,
    /// Limits for single packet types by packet name, on top of the budget of the session state.
    pub packets: BTreeMap<String, PacketRateConfig>,
    pub login_timeout: Interval,
    pub idle_timeout: Interval,
    pub max_outgoing_queue: usize,
    pub max_chat_length: usize,
    pub max_command_length: usize,
}

impl Default for NetworkLimitsConfig {
    fn default() -> Self {
        Self {
            login: BudgetConfig::new(100, 200, 1024 * 1024, 4 * 1024 * 1024),
            setup: BudgetConfig::new(250, 500, 2 * 1024 * 1024, 8 * 1024 * 1024),
            play: BudgetConfig::new(500, 1000, 2 * 1024 * 1024, 8 * 1024 * 1024),
            packets: PACKET_RATES.into_iter().map(|(name, rate)| (name.to_owned(), rate)).collect(),
            login_timeout: Interval::every(Duration::from_secs(60)),
            idle_timeout: Interval::every(Duration::from_secs(120)),
            max_outgoing_queue: 8 * 1024 * 1024,
            max_chat_length: 512,
            max_command_length: 2048,
        }
    }
}

impl NetworkLimitsConfig {
    /// The limit of a packet type. Types and actions the config leaves out keep their default.
    pub fn packet_rate(&self, name: &str) -> Option<PacketRateConfig> {
        let default = PACKET_RATES.iter().find(|(packet, _)| *packet == name).map(|(_, rate)| *rate);
        let Some(configured) = self.packets.get(name) else { return default };
        Some(PacketRateConfig {
            action: configured.action.or(default.and_then(|rate| rate.action)),
            ..*configured
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ZLibConfig {
    pub threshold: u16,
    pub level: u8,
}

impl Default for ZLibConfig {
    fn default() -> Self {
        Self { threshold: 1, level: 6 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct SnappyConfig {
    pub threshold: u16,
}

impl Default for SnappyConfig {
    fn default() -> Self {
        Self { threshold: 1 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkChunksConfig {
    pub subchunks: bool,
    pub cache: bool,
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct LevelConfig {
    pub name: String,
    pub seed: LevelSeed,
    pub chunk_saving: ChunkSaving,
    #[serde(alias = "max_view_distance")]
    pub view_distance: i32,
    /// How many chunks around each player blocks and actors are ticked in, such as flowing fluids and random ticks. 0 ticks nothing.
    pub tick_distance: i32,
    pub scheduled_ticks_per_chunk: NonZeroUsize,
    /// How many generated pieces of each kind to keep per player for neighbouring chunks, as a multiple of the chunks in the player's view.
    pub retention_budget: f64,
    /// How many chunks beyond the loaded area a player is assumed to be able to walk before the generator has to be ready, which is how far outside
    /// the view generated pieces are kept for. A higher value uses more memory and regenerates less for a player on the move.
    pub lookahead: i32,
    /// How many chunks to keep after they leave every player's view, as a multiple of the chunks in a view. A player who walks back to them does not wait for
    /// them to generate again. 0 drops them at once.
    pub chunk_cache: f64,
    pub autosave: Interval,
    pub database: DatabaseConfig,
}

impl Default for LevelConfig {
    fn default() -> Self {
        Self {
            name: String::from("world"),
            seed: LevelSeed::default(),
            chunk_saving: ChunkSaving::default(),
            view_distance: 32,
            tick_distance: 4,
            scheduled_ticks_per_chunk: NonZeroUsize::new(100).expect("100 is not zero"),
            retention_budget: 8.0,
            lookahead: 0,
            chunk_cache: 0.5,
            autosave: Interval::every(Duration::from_secs(60)),
            database: DatabaseConfig::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    pub compression: u8,
    pub auto_compaction: Interval,
    pub shutdown_compaction: bool,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            compression: 6,
            auto_compaction: Interval::every(Duration::from_secs(300)),
            shutdown_compaction: false,
        }
    }
}

impl ConfigSection for ServerConfig {
    const NAME: &'static str = "server";
}

impl ConfigSection for NetworkConfig {
    const NAME: &'static str = "network";
}

impl ConfigSection for LevelConfig {
    const NAME: &'static str = "level";
}

impl ConfigSection for PermissionConfig {
    const NAME: &'static str = "permissions";
}
