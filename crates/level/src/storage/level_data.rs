use super::{StorageError, StorageResult};
use crate::world_state::{Difficulty, GameRules, TICKS_PER_DAY, Weather, WorldState};
use glam::IVec3;
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::warn;

const STORAGE_VERSION: i32 = 10;
const CHORUS_KEY: &str = "chorus";
const VOID_FLAT_WORLD_LAYERS: &str = r#"{"biome_id":1,"block_layers":[{"block_name":"minecraft:air","count":1}],"encoding_version":6,"preset_id":"TheVoid","world_version":"version.post_1_18"}"#;
pub const UNSET_SPAWN_Y: i32 = i16::MAX as i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldGenerator {
    Infinite,
    Void,
}

#[derive(Clone, Debug)]
pub struct LevelData {
    pub name: String,
    pub seed: i64,
    pub spawn: IVec3,
    pub start_count: i64,
    pub generator: Option<WorldGenerator>,
    pub chorus: nbtx::Compound,
    pub state: WorldState,
}

pub(super) fn decode_level_data(bytes: &[u8]) -> StorageResult<LevelData> {
    let mut body = bytes.get(8..).ok_or(StorageError::Malformed("level.dat header"))?;
    let tag: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(&mut body)?;

    let int = |key: &str| match tag.get(key) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    };
    let long = |key: &str| match tag.get(key) {
        Some(nbtx::Value::Long(value)) => Some(*value),
        _ => None,
    };
    let float = |key: &str| match tag.get(key) {
        Some(nbtx::Value::Float(value)) => Some(*value),
        _ => None,
    };
    let flag = |key: &str| match tag.get(key) {
        Some(nbtx::Value::Byte(value)) => Some(*value != 0),
        _ => None,
    };
    let seed = long("RandomSeed").ok_or(StorageError::Malformed("level.dat RandomSeed"))?;
    let name = match tag.get("LevelName") {
        Some(nbtx::Value::String(name)) => name.to_string(),
        _ => String::new(),
    };
    let spawn = IVec3::new(int("SpawnX").unwrap_or(0), int("SpawnY").unwrap_or(UNSET_SPAWN_Y), int("SpawnZ").unwrap_or(0));
    let defaults = WorldState::default();
    let chorus = match tag.get(CHORUS_KEY) {
        Some(nbtx::Value::Compound(chorus)) => chorus.clone(),
        _ => nbtx::Compound::new(),
    };
    let state = WorldState {
        time: long("Time").map_or(defaults.time, |time| time.rem_euclid(TICKS_PER_DAY)),
        world_ticks: long("currentTick").unwrap_or(defaults.world_ticks).max(0),
        daylight_cycle: flag("dodaylightcycle").unwrap_or(defaults.daylight_cycle),
        difficulty: int("Difficulty").map_or(defaults.difficulty, Difficulty::from_id),
        default_gamemode: int("GameType").unwrap_or(defaults.default_gamemode),
        rules: GameRules {
            random_tick_speed: int("randomtickspeed").unwrap_or(defaults.rules.random_tick_speed),
            keep_inventory: flag("keepinventory").unwrap_or(defaults.rules.keep_inventory),
            do_mob_spawning: flag("domobspawning").unwrap_or(defaults.rules.do_mob_spawning),
            do_mob_loot: flag("domobloot").unwrap_or(defaults.rules.do_mob_loot),
            pvp: flag("pvp").unwrap_or(defaults.rules.pvp),
            show_coordinates: flag("showcoordinates").unwrap_or(defaults.rules.show_coordinates),
            show_tags: flag("showtags").unwrap_or(defaults.rules.show_tags),
            do_weather_cycle: flag("doweathercycle").unwrap_or(defaults.rules.do_weather_cycle),
            natural_regeneration: flag("naturalregeneration").unwrap_or(defaults.rules.natural_regeneration),
            recipes_unlock: flag("recipesunlock").unwrap_or(defaults.rules.recipes_unlock),
            players_sleeping_percentage: int("playerssleepingpercentage").unwrap_or(defaults.rules.players_sleeping_percentage),
            respawn_blocks_explode: flag("respawnblocksexplode").unwrap_or(defaults.rules.respawn_blocks_explode),
            locator_bar: flag("locatorbar").unwrap_or(defaults.rules.locator_bar),
        },
        time_sync_pending: false,
        weather: Weather::from_saved(
            float("rainLevel").unwrap_or(0.0),
            int("rainTime").unwrap_or(0),
            float("lightningLevel").unwrap_or(0.0),
            int("lightningTime").unwrap_or(0),
        ),
    };
    Ok(LevelData {
        name,
        seed,
        spawn,
        start_count: long("worldStartCount").unwrap_or(0),
        generator: None,
        chorus,
        state,
    })
}

pub(super) fn encode_level_data(existing: Option<&[u8]>, data: &LevelData) -> StorageResult<Vec<u8>> {
    let last_played = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64);
    let mut tag = existing
        .and_then(|bytes| {
            let mut body = bytes.get(8..)?;
            match nbtx::from_le_bytes::<nbtx::Value>(&mut body).ok()? {
                nbtx::Value::Compound(tag) => Some(tag),
                _ => None,
            }
        })
        .unwrap_or_default();
    let flag = |value: bool| nbtx::Value::Byte(value as i8);
    let state = &data.state;
    tag.insert("LevelName".into(), nbtx::Value::String(data.name.as_str().into()));
    tag.insert("RandomSeed".into(), nbtx::Value::Long(data.seed));
    tag.insert("SpawnX".into(), nbtx::Value::Int(data.spawn.x));
    tag.insert("SpawnY".into(), nbtx::Value::Int(data.spawn.y));
    tag.insert("SpawnZ".into(), nbtx::Value::Int(data.spawn.z));
    tag.insert("StorageVersion".into(), nbtx::Value::Int(STORAGE_VERSION));
    match data.generator {
        Some(WorldGenerator::Infinite) => {
            tag.insert("Generator".into(), nbtx::Value::Int(1));
            tag.shift_remove("FlatWorldLayers".as_bytes());
        }
        Some(WorldGenerator::Void) => {
            tag.insert("Generator".into(), nbtx::Value::Int(2));
            tag.insert("FlatWorldLayers".into(), nbtx::Value::String(VOID_FLAT_WORLD_LAYERS.into()));
        }
        None => {
            tag.entry("Generator".into()).or_insert(nbtx::Value::Int(1));
        }
    }
    tag.insert("LastPlayed".into(), nbtx::Value::Long(last_played));
    tag.insert("worldStartCount".into(), nbtx::Value::Long(data.start_count));
    if data.chorus.is_empty() {
        tag.shift_remove(CHORUS_KEY.as_bytes());
    } else {
        tag.insert(CHORUS_KEY.into(), nbtx::Value::Compound(data.chorus.clone()));
    }
    tag.insert("Time".into(), nbtx::Value::Long(state.time));
    tag.insert("currentTick".into(), nbtx::Value::Long(state.world_ticks));
    tag.insert("dodaylightcycle".into(), flag(state.daylight_cycle));
    tag.insert("Difficulty".into(), nbtx::Value::Int(state.difficulty.id()));
    tag.insert("GameType".into(), nbtx::Value::Int(state.default_gamemode));
    tag.insert("randomtickspeed".into(), nbtx::Value::Int(state.rules.random_tick_speed));
    tag.insert("keepinventory".into(), flag(state.rules.keep_inventory));
    tag.insert("domobspawning".into(), flag(state.rules.do_mob_spawning));
    tag.insert("domobloot".into(), flag(state.rules.do_mob_loot));
    tag.insert("pvp".into(), flag(state.rules.pvp));
    tag.insert("showcoordinates".into(), flag(state.rules.show_coordinates));
    tag.insert("showtags".into(), flag(state.rules.show_tags));
    tag.insert("doweathercycle".into(), flag(state.rules.do_weather_cycle));
    tag.insert("naturalregeneration".into(), flag(state.rules.natural_regeneration));
    tag.insert("recipesunlock".into(), flag(state.rules.recipes_unlock));
    tag.insert("playerssleepingpercentage".into(), nbtx::Value::Int(state.rules.players_sleeping_percentage));
    tag.insert("respawnblocksexplode".into(), flag(state.rules.respawn_blocks_explode));
    tag.insert("locatorbar".into(), flag(state.rules.locator_bar));
    tag.insert("rainLevel".into(), nbtx::Value::Float(state.weather.rain_level));
    tag.insert("rainTime".into(), nbtx::Value::Int(state.weather.rain_time));
    tag.insert("lightningLevel".into(), nbtx::Value::Float(state.weather.lightning_level));
    tag.insert("lightningTime".into(), nbtx::Value::Int(state.weather.lightning_time));
    let body = nbtx::to_le_bytes(&nbtx::Value::Compound(tag))?;

    let mut bytes = Vec::with_capacity(body.len() + 8);
    bytes.extend(STORAGE_VERSION.to_le_bytes());
    bytes.extend((body.len() as i32).to_le_bytes());
    bytes.extend(body);
    Ok(bytes)
}

pub(super) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.sync_all()
}

pub(super) fn read_level_data(folder: &Path) -> StorageResult<Option<LevelData>> {
    let path = folder.join("level.dat");
    if !path.exists() {
        return Ok(None);
    }
    let current = std::fs::read(&path).map_err(StorageError::from).and_then(|bytes| decode_level_data(&bytes));
    match current {
        Ok(data) => Ok(Some(data)),
        Err(err) => match std::fs::read(folder.join("level.dat_old")).map(|bytes| decode_level_data(&bytes)) {
            Ok(Ok(data)) => {
                warn!("level.dat could not be read ({err}), using level.dat_old");
                Ok(Some(data))
            }
            _ => Err(err),
        },
    }
}

pub(super) fn write_level_data(folder: &Path, data: &LevelData) -> StorageResult<()> {
    let path = folder.join("level.dat");
    let existing = std::fs::read(&path).ok().filter(|bytes| decode_level_data(bytes).is_ok());
    let encoded = encode_level_data(existing.as_deref(), data)?;
    let temporary = folder.join("level.dat.tmp");
    write_synced(&temporary, &encoded)?;
    if existing.is_some() {
        std::fs::copy(&path, folder.join("level.dat_old"))?;
    }
    std::fs::rename(&temporary, &path)?;
    std::fs::write(folder.join("levelname.txt"), &data.name)?;
    Ok(())
}

#[cfg(test)]
#[path = "level_data_tests.rs"]
mod level_data_tests;
