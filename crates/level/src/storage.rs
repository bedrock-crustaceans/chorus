use crate::chunk::{BlockEntity, Chunk, PendingTick};
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use crate::fluid::PendingUpdate;
use crate::player_data::PlayerData;
use crate::sub_chunk::SubChunk;
use crate::world_state::{Difficulty, GameRules, TICKS_PER_DAY, Weather, WorldState};
use bedrock::level::db::{CompactionMode, Database, OpenOptions, WriteBatch};
use chorus_block::block_permutation::BlockPermutation;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::block_upgrade::{UpgradedBlockState, upgrade_block_state};
use chorus_block::hash_utils::HashUtils;
use chorus_block::state::block_state::BlockState;
use glam::IVec3;
use std::collections::{HashMap, HashSet};
use std::fmt::{Display, Formatter};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::{debug, error, info, warn};

const CHUNK_VERSION: u8 = 40;
const SUB_CHUNK_VERSION: u8 = 9;
const STORAGE_VERSION: i32 = 10;
const CHORUS_KEY: &str = "chorus";
const FINALIZED: i32 = 2;
const PLAINS: i32 = 1;
const POOL_COMPACTION_SLICE: Duration = Duration::from_millis(50);
const TICK_COMPACTION_BUDGET: Duration = Duration::from_millis(10);

const TAG_DATA_3D: u8 = 0x2b;
const TAG_VERSION: u8 = 0x2c;
const TAG_SUB_CHUNK: u8 = 0x2f;
const TAG_BLOCK_ENTITY: u8 = 0x31;
const TAG_PENDING_TICKS: u8 = 0x33;
const TAG_FINALIZED_STATE: u8 = 0x36;

#[derive(Debug)]
pub enum StorageError {
    Database(String),
    Io(std::io::Error),
    Nbt(nbtx::Error),
    Malformed(&'static str),
}

impl Display for StorageError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(message) => write!(f, "database error: {message}"),
            Self::Io(error) => write!(f, "io error: {error}"),
            Self::Nbt(error) => write!(f, "nbt error: {error}"),
            Self::Malformed(what) => write!(f, "malformed {what}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<nbtx::Error> for StorageError {
    fn from(error: nbtx::Error) -> Self {
        Self::Nbt(error)
    }
}

fn database_error(error: impl Display) -> StorageError {
    StorageError::Database(error.to_string())
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Clone, Debug)]
pub struct LevelData {
    pub name: String,
    pub seed: i64,
    pub spawn: IVec3,
    pub start_count: i64,
    pub chorus: nbtx::Compound,
    pub state: WorldState,
}

fn decode_level_data(bytes: &[u8]) -> StorageResult<LevelData> {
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
    let spawn = IVec3::new(int("SpawnX").unwrap_or(0), int("SpawnY").unwrap_or(i16::MAX as i32), int("SpawnZ").unwrap_or(0));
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
            pvp: flag("pvp").unwrap_or(defaults.rules.pvp),
            show_coordinates: flag("showcoordinates").unwrap_or(defaults.rules.show_coordinates),
            do_weather_cycle: flag("doweathercycle").unwrap_or(defaults.rules.do_weather_cycle),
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
        chorus,
        state,
    })
}

fn encode_level_data(existing: Option<&[u8]>, data: &LevelData) -> StorageResult<Vec<u8>> {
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
    tag.insert("Generator".into(), nbtx::Value::Int(1));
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
    tag.insert("pvp".into(), flag(state.rules.pvp));
    tag.insert("showcoordinates".into(), flag(state.rules.show_coordinates));
    tag.insert("doweathercycle".into(), flag(state.rules.do_weather_cycle));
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

type PendingWrite = (Vec<u8>, Option<Arc<[u8]>>);
type PendingWrites = HashMap<Vec<u8>, Option<Arc<[u8]>>>;

fn io_pool() -> Option<&'static bevy_tasks::TaskPool> {
    bevy_tasks::IoTaskPool::try_get()
        .map(|pool| &**pool)
        .filter(|pool| pool.thread_num() > 0)
        .or_else(|| bevy_tasks::AsyncComputeTaskPool::try_get().map(|pool| &**pool).filter(|pool| pool.thread_num() > 0))
}

pub fn spawn_io(work: impl FnOnce() + Send + 'static) {
    match io_pool() {
        Some(pool) => pool.spawn(async move { work() }).detach(),
        None => work(),
    }
}

#[derive(Default)]
struct CompactionProgress {
    started: Option<std::time::Instant>,
    slices: u32,
}

#[derive(Default)]
struct UnresolvedBlocks {
    reported_unknown: HashSet<String>,
    reported_state_fallback: HashSet<String>,
    suppressed: u64,
    last_summary: Option<Instant>,
}

impl UnresolvedBlocks {
    fn report_unknown(&mut self, name: &str, states: &nbtx::Compound) {
        if self.reported_unknown.insert(name.to_owned()) {
            warn!(block = name, states = ?states, "block state is not registered after upgrading; substituting minecraft:unknown");
        } else {
            self.suppressed = self.suppressed.saturating_add(1);
        }
        self.summarise();
    }

    fn report_state_fallback(&mut self, name: &str, states: &nbtx::Compound) {
        if self.reported_state_fallback.insert(name.to_owned()) {
            warn!(block = name, states = ?states, "block state is not registered after upgrading; using the block's default permutation");
        } else {
            self.suppressed = self.suppressed.saturating_add(1);
        }
        self.summarise();
    }

    fn summarise(&mut self) {
        let now = Instant::now();
        if self.last_summary.is_none_or(|last| now.duration_since(last) >= Duration::from_secs(60)) {
            if self.suppressed > 0 {
                warn!(
                    count = self.suppressed,
                    distinct_unknown = self.reported_unknown.len(),
                    distinct_state_fallback = self.reported_state_fallback.len(),
                    "additional block states could not be resolved cleanly"
                );
                self.suppressed = 0;
            }
            self.last_summary = Some(now);
        }
    }
}

pub struct LevelStorage {
    path: PathBuf,
    db: Mutex<Database>,
    pending: Mutex<PendingWrites>,
    flushing: AtomicBool,
    compacting: AtomicBool,
    compaction: Mutex<CompactionProgress>,
    air_id: i32,
    unknown_id: i32,
    permutations: Arc<HashMap<i32, BlockPermutation>>,
    default_block_ids: HashMap<String, i32>,
    block_nbt: HashMap<i32, OnceLock<Arc<[u8]>>>,
    block_ids: Mutex<HashMap<Vec<u8>, i32>>,
    unresolved: Mutex<UnresolvedBlocks>,
}

impl LevelStorage {
    pub fn open(path: impl AsRef<Path>, registry: &BlockRegistry, compression_level: u8) -> StorageResult<Self> {
        let path = path.as_ref().to_path_buf();
        let db_path = path.join("db");
        std::fs::create_dir_all(&db_path)?;
        let options = OpenOptions {
            compaction_mode: CompactionMode::Manual,
            compression_level,
        };
        let db = Database::open_with(db_path.to_string_lossy(), options).map_err(database_error)?;

        let mut default_block_ids = HashMap::new();
        for id in registry.get_all_block_ids() {
            if let Some(permutation) = registry.get_permutation(id) {
                default_block_ids.entry(permutation.get_identifier().to_owned()).or_insert(id);
            }
        }

        Ok(Self {
            path,
            db: Mutex::new(db),
            pending: Mutex::new(HashMap::new()),
            flushing: AtomicBool::new(false),
            compacting: AtomicBool::new(false),
            compaction: Mutex::new(CompactionProgress::default()),
            air_id: registry.get_block_id("minecraft:air").expect("air is registered"),
            unknown_id: registry.get_block_id("minecraft:unknown").unwrap_or(-2),
            permutations: registry.permutation_table(),
            default_block_ids,
            block_nbt: registry.permutations().map(|permutation| (permutation.get_hash(), OnceLock::new())).collect(),
            block_ids: Mutex::new(HashMap::new()),
            unresolved: Mutex::new(UnresolvedBlocks::default()),
        })
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        let Some(nbtx::Value::String(name)) = tag.get("name".as_bytes()) else { return None };
        let states = match tag.get("states".as_bytes()) {
            Some(nbtx::Value::Compound(states)) => states.clone(),
            _ => nbtx::Compound::new(),
        };
        let version = match tag.get("version".as_bytes()) {
            Some(nbtx::Value::Int(version)) => *version,
            _ => 0,
        };
        Some(self.resolve_block(&upgrade_block_state(&name.to_string(), states, version)))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn pending(&self) -> MutexGuard<'_, PendingWrites> {
        self.pending.lock().expect("pending writes lock poisoned")
    }

    fn get(&self, key: &[u8]) -> StorageResult<Option<Vec<u8>>> {
        if let Some(value) = self.pending().get(key) {
            return Ok(value.as_ref().map(|value| value.to_vec()));
        }
        let db = self.db.lock().expect("level database lock poisoned");
        Ok(db.get(key).map_err(database_error)?.map(Vec::from))
    }

    fn put(&self, key: Vec<u8>, value: Vec<u8>) {
        self.pending().insert(key, Some(value.into()));
    }

    fn remove(&self, key: Vec<u8>) {
        self.pending().insert(key, None);
    }

    pub fn pending_writes(&self) -> usize {
        self.pending().len()
    }

    fn flush(&self) -> StorageResult<()> {
        let batch: Vec<PendingWrite> = self.pending().iter().map(|(key, value)| (key.clone(), value.clone())).collect();
        if batch.is_empty() {
            return Ok(());
        }
        let mut write = WriteBatch::new();
        for (key, value) in &batch {
            match value {
                Some(value) => write.insert(key, value),
                None => write.remove(key),
            }
        }
        self.db.lock().expect("level database lock poisoned").write(write).map_err(database_error)?;
        let mut pending = self.pending();
        for (key, written) in batch {
            let unchanged = match (pending.get(&key), &written) {
                (Some(Some(current)), Some(written)) => Arc::ptr_eq(current, written),
                (Some(None), None) => true,
                _ => false,
            };
            if unchanged {
                pending.remove(&key);
            }
        }
        Ok(())
    }

    pub fn schedule_flush(self: &Arc<Self>) {
        if self.pending().is_empty() || self.flushing.swap(true, Ordering::AcqRel) {
            return;
        }
        let storage = self.clone();
        spawn_io(move || {
            loop {
                let result = storage.flush();
                storage.flushing.store(false, Ordering::Release);
                if let Err(err) = result {
                    let _tag = tracing::info_span!("level").entered();
                    error!("failed to write to disk: {err}");
                    return;
                }
                if storage.pending().is_empty() || storage.flushing.swap(true, Ordering::AcqRel) {
                    return;
                }
            }
        });
    }

    pub fn schedule_compaction(self: &Arc<Self>) -> bool {
        if self.compacting.swap(true, Ordering::AcqRel) {
            return false;
        }
        if io_pool().is_none() {
            return true;
        }
        let storage = self.clone();
        spawn_io(move || {
            loop {
                storage.flush_if_idle();
                if !storage.compact_step(POOL_COMPACTION_SLICE) {
                    break;
                }
            }
        });
        true
    }

    pub fn is_compacting(&self) -> bool {
        self.compacting.load(Ordering::Acquire)
    }

    pub fn disk_size(&self) -> u64 {
        std::fs::read_dir(self.path.join("db"))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok()?.metadata().ok())
                    .filter(|metadata| metadata.is_file())
                    .map(|metadata| metadata.len())
                    .sum()
            })
            .unwrap_or(0)
    }

    #[tracing::instrument(name = "level", skip_all)]
    fn flush_if_idle(&self) {
        if self.pending().is_empty() || self.flushing.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Err(err) = self.flush() {
            error!("failed to write to disk: {err}");
        }
        self.flushing.store(false, Ordering::Release);
    }

    pub fn step_compaction(&self) {
        if io_pool().is_none() && self.compacting.load(Ordering::Acquire) {
            self.compact_step(TICK_COMPACTION_BUDGET);
        }
    }

    #[tracing::instrument(name = "level", skip_all)]
    fn compact_step(&self, budget: Duration) -> bool {
        let started = std::time::Instant::now();
        let more = match self.db.lock().expect("level database lock poisoned").compact_step(budget) {
            Ok(more) => more,
            Err(err) => {
                error!("failed to compact the database: {err}");
                false
            }
        };

        let mut progress = self.compaction.lock().expect("compaction progress lock poisoned");
        progress.slices += 1;
        let first = progress.started.is_none();
        let since = *progress.started.get_or_insert(started);
        if more && first {
            info!("compacting the database");
        }
        if !more {
            let elapsed = since.elapsed();
            if first {
                debug!("compacted the database in {elapsed:.2?}");
            } else {
                info!("compacted the database in {:.1}s over {} slices", elapsed.as_secs_f64(), progress.slices);
            }
            *progress = CompactionProgress::default();
            self.compacting.store(false, Ordering::Release);
        }
        more
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub fn compact_blocking(&self) -> StorageResult<()> {
        self.flush_blocking()?;
        let started = std::time::Instant::now();
        self.db.lock().expect("level database lock poisoned").compact().map_err(database_error)?;
        info!("compacted the database in {:.1}s", started.elapsed().as_secs_f64());
        Ok(())
    }

    pub fn flush_blocking(&self) -> StorageResult<()> {
        while self.flushing.swap(true, Ordering::AcqRel) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let result = self.flush();
        self.flushing.store(false, Ordering::Release);
        result
    }

    pub fn read_level_data(&self) -> StorageResult<Option<LevelData>> {
        let path = self.path.join("level.dat");
        if !path.exists() {
            return Ok(None);
        }
        decode_level_data(&std::fs::read(path)?).map(Some)
    }

    pub fn write_level_data(&self, data: &LevelData) -> StorageResult<()> {
        let path = self.path.join("level.dat");
        let existing = std::fs::read(&path).ok();
        std::fs::write(path, encode_level_data(existing.as_deref(), data)?)?;
        std::fs::write(self.path.join("levelname.txt"), &data.name)?;
        Ok(())
    }

    pub fn save_chunk(&self, dimension: DimensionType, chunk: &Chunk, current_tick: i64) -> StorageResult<()> {
        let id = dimension.id();
        let (x, z) = (chunk.x, chunk.z);
        self.put(key(id, x, z, TAG_VERSION, None), vec![CHUNK_VERSION]);

        for (offset, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
            let index = chunk.min_sub_chunk_y().wrapping_add(offset as i8);
            let sub_key = key(id, x, z, TAG_SUB_CHUNK, Some(index));
            if sub_chunk.is_all_air() && sub_chunk.layers().iter().skip(1).all(|layer| layer.count(self.air_id) == 4096) {
                self.remove(sub_key);
            } else {
                self.put(sub_key, self.encode_sub_chunk(sub_chunk, index)?);
            }
        }

        let mut data_3d = Vec::with_capacity(512 + chunk.sub_chunk_count() * 8);
        for height in self.heightmap(chunk) {
            data_3d.extend(height.to_le_bytes());
        }
        for sub_chunk in chunk.sub_chunks() {
            sub_chunk.biomes().write_biomes_disk(&mut data_3d);
        }
        self.put(key(id, x, z, TAG_DATA_3D, None), data_3d);

        let entities_key = key(id, x, z, TAG_BLOCK_ENTITY, None);
        if chunk.block_entities().is_empty() {
            self.remove(entities_key);
        } else {
            let mut entities = Vec::new();
            for entity in chunk.block_entities() {
                nbtx::to_le_bytes_in(&mut entities, &entity.data)?;
            }
            self.put(entities_key, entities);
        }

        let ticks_key = key(id, x, z, TAG_PENDING_TICKS, None);
        if chunk.fluid_updates().is_empty() {
            self.remove(ticks_key);
        } else {
            self.put(ticks_key, self.encode_pending_ticks(chunk)?);
        }

        let ticks_key = pending_ticks_key(id, x, z);
        if chunk.pending_ticks().is_empty() {
            self.remove(ticks_key);
        } else {
            self.put(ticks_key, self.encode_block_ticks(chunk.pending_ticks(), current_tick)?);
        }

        self.put(key(id, x, z, TAG_FINALIZED_STATE, None), FINALIZED.to_le_bytes().to_vec());
        Ok(())
    }

    fn encode_pending_ticks(&self, chunk: &Chunk) -> StorageResult<Vec<u8>> {
        let mut ticks = Vec::with_capacity(chunk.fluid_updates().len());
        for update in chunk.fluid_updates() {
            let block = chunk.get_block((update.pos.x & 15) as u8, update.pos.y, (update.pos.z & 15) as u8, 0).unwrap_or(self.air_id);
            let id = if self.permutations.contains_key(&block) { block } else { self.air_id };
            let mut tick = nbtx::Compound::new();
            tick.insert("blockState".into(), self.permutations.get(&id).expect("air is registered").to_nbt());
            tick.insert("time".into(), nbtx::Value::Long(update.delay as i64));
            tick.insert("x".into(), nbtx::Value::Int(update.pos.x));
            tick.insert("y".into(), nbtx::Value::Int(update.pos.y));
            tick.insert("z".into(), nbtx::Value::Int(update.pos.z));
            ticks.push(tick);
        }
        let mut root = nbtx::Compound::new();
        root.insert("currentTick".into(), nbtx::Value::Int(0));
        root.insert("tickList".into(), nbtx::Value::List(nbtx::ValueList::Compound(ticks)));
        let mut bytes = Vec::new();
        nbtx::to_le_bytes_in(&mut bytes, &nbtx::Value::Compound(root))?;
        Ok(bytes)
    }

    fn encode_block_ticks(&self, ticks: &[PendingTick], current_tick: i64) -> StorageResult<Vec<u8>> {
        let mut list = Vec::with_capacity(ticks.len());
        let mut dropped = 0usize;
        for tick in ticks {
            let state = self
                .block_nbt
                .contains_key(&tick.block_id)
                .then(|| self.block_nbt(tick.block_id).ok())
                .flatten()
                .and_then(|bytes| nbtx::from_le_bytes::<nbtx::Value>(&mut &*bytes).ok());
            let Some(state) = state else {
                dropped += 1;
                continue;
            };
            let mut entry = nbtx::Compound::new();
            entry.insert("x".into(), nbtx::Value::Int(tick.position[0]));
            entry.insert("y".into(), nbtx::Value::Int(tick.position[1]));
            entry.insert("z".into(), nbtx::Value::Int(tick.position[2]));
            entry.insert("time".into(), nbtx::Value::Long(tick.time));
            entry.insert("blockState".into(), state);
            list.push(entry);
        }
        if dropped > 0 {
            warn!("dropped {dropped} pending ticks with unknown blocks while saving a chunk");
        }
        let mut root = nbtx::Compound::new();
        root.insert("currentTick".into(), nbtx::Value::Long(current_tick));
        root.insert("tickList".into(), nbtx::Value::List(nbtx::ValueList::Compound(list)));
        Ok(nbtx::to_le_bytes(&nbtx::Value::Compound(root))?)
    }

    fn decode_block_ticks(&self, data: &[u8], current_tick: i64) -> StorageResult<Vec<PendingTick>> {
        let nbtx::Value::Compound(root) = nbtx::from_le_bytes(&mut &*data)? else {
            return Err(StorageError::Malformed("pending ticks"));
        };
        let saved_at = match root.get("currentTick".as_bytes()) {
            Some(nbtx::Value::Long(tick)) => *tick,
            _ => return Err(StorageError::Malformed("pending ticks clock")),
        };
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = root.get("tickList".as_bytes()) else {
            return Ok(Vec::new());
        };
        let mut ticks = Vec::with_capacity(entries.len());
        for entry in entries {
            let coordinate = |name: &str| match entry.get(name.as_bytes()) {
                Some(nbtx::Value::Int(value)) => Ok(*value),
                _ => Err(StorageError::Malformed("pending tick position")),
            };
            let Some(nbtx::Value::Long(time)) = entry.get("time".as_bytes()) else {
                return Err(StorageError::Malformed("pending tick time"));
            };
            let Some(nbtx::Value::Compound(state)) = entry.get("blockState".as_bytes()) else {
                return Err(StorageError::Malformed("pending tick block"));
            };
            let Some(nbtx::Value::String(name)) = state.get("name".as_bytes()) else {
                return Err(StorageError::Malformed("pending tick block name"));
            };
            let states = match state.get("states".as_bytes()) {
                Some(nbtx::Value::Compound(states)) => states.clone(),
                _ => nbtx::Compound::new(),
            };
            ticks.push(PendingTick {
                position: [coordinate("x")?, coordinate("y")?, coordinate("z")?],
                block_id: HashUtils::hash_block_nbt(&name.to_string(), states),
                time: rebase_tick(*time, saved_at, current_tick),
            });
        }
        Ok(ticks)
    }

    fn encode_sub_chunk(&self, sub_chunk: &SubChunk, index: i8) -> StorageResult<Vec<u8>> {
        let layers = sub_chunk.layers();
        let used = if layers.len() > 1 && layers[1..].iter().any(|layer| layer.count(self.air_id) != 4096) {
            layers.len()
        } else {
            1
        };
        let mut buf = vec![SUB_CHUNK_VERSION, used as u8, index as u8];
        let mut failure = None;
        for layer in &layers[..used] {
            layer.write_blocks_disk(&mut buf, |id, buf| match self.block_nbt(id) {
                Ok(nbt) => buf.extend_from_slice(&nbt),
                Err(err) => {
                    failure.get_or_insert(err);
                }
            });
        }
        match failure {
            Some(err) => Err(err),
            None => Ok(buf),
        }
    }

    fn block_nbt(&self, id: i32) -> StorageResult<Arc<[u8]>> {
        let cell = self.block_nbt.get(&id).or_else(|| self.block_nbt.get(&self.air_id)).expect("air is registered");
        if let Some(nbt) = cell.get() {
            return Ok(Arc::clone(nbt));
        }
        let id = if self.permutations.contains_key(&id) { id } else { self.air_id };
        let permutation = self.permutations.get(&id).expect("air is registered");
        let mut bytes = Vec::new();
        nbtx::to_le_bytes_in(&mut bytes, &permutation.to_nbt())?;
        Ok(Arc::clone(cell.get_or_init(|| bytes.into())))
    }

    fn heightmap(&self, chunk: &Chunk) -> [i16; 256] {
        let min_y = chunk.min_sub_chunk_y() as i32 * 16;
        let top = (chunk.highest_non_air_sub_chunk_y_relative() as i32 + 1) * 16 - 1;
        let mut heights = [0i16; 256];
        for z in 0..16u8 {
            for x in 0..16u8 {
                let mut y = top;
                while y >= min_y && chunk.get_block(x, y, z, 0).is_none_or(|block| block == self.air_id) {
                    y -= 1;
                }
                heights[((z as usize) << 4) | x as usize] = (y + 1 - min_y) as i16;
            }
        }
        heights
    }

    pub fn load_chunk(&self, dimension: DimensionType, definition: DimensionDefinition, x: i32, z: i32, current_tick: i64) -> StorageResult<Option<Chunk>> {
        let id = dimension.id();
        if self.get(&key(id, x, z, TAG_VERSION, None))?.is_none() {
            return Ok(None);
        }

        let min = definition.min_sub_chunk_y();
        let count = definition.sub_chunk_count();
        let biomes = match self.get(&key(id, x, z, TAG_DATA_3D, None))? {
            Some(data) => decode_biomes(&data, count)?,
            None => vec![[PLAINS; 4096]; count],
        };

        let mut sub_chunks = Vec::with_capacity(count);
        for (offset, biomes) in biomes.iter().enumerate() {
            let index = min.wrapping_add(offset as i8);
            let sub_chunk = match self.get(&key(id, x, z, TAG_SUB_CHUNK, Some(index)))? {
                Some(data) => {
                    let layers = self.decode_sub_chunk(&data)?;
                    let air = [self.air_id; 4096];
                    SubChunk::from_layers(layers.first().unwrap_or(&air), layers.get(1), biomes, self.air_id)
                }
                None => SubChunk::from_layers(&[self.air_id; 4096], None, biomes, self.air_id),
            };
            sub_chunks.push(sub_chunk);
        }

        let mut block_entities = Vec::new();
        if let Some(data) = self.get(&key(id, x, z, TAG_BLOCK_ENTITY, None))? {
            let mut reader = data.as_slice();
            while !reader.is_empty() {
                let data: nbtx::Value = nbtx::from_le_bytes(&mut reader)?;
                let y = match &data {
                    nbtx::Value::Compound(tag) => match tag.get("y".as_bytes()) {
                        Some(nbtx::Value::Int(y)) => *y,
                        _ => continue,
                    },
                    _ => continue,
                };
                block_entities.push(BlockEntity { y, data });
            }
        }

        let fluid_updates = match self.get(&key(id, x, z, TAG_PENDING_TICKS, None))? {
            Some(data) => decode_pending_ticks(&data),
            None => Vec::new(),
        };

        let pending_ticks = match self.get(&pending_ticks_key(id, x, z))? {
            Some(data) => self.decode_block_ticks(&data, current_tick).unwrap_or_else(|err| {
                warn!("dropping the pending ticks of chunk ({x}, {z}): {err}");
                Vec::new()
            }),
            None => Vec::new(),
        };

        let mut chunk = Chunk::from_sub_chunks(x, z, min, sub_chunks, block_entities).with_pending_ticks(pending_ticks);
        chunk.set_fluid_updates(fluid_updates);
        Ok(Some(chunk))
    }

    fn decode_sub_chunk(&self, data: &[u8]) -> StorageResult<Vec<[i32; 4096]>> {
        let mut reader = data;
        let version = read_u8(&mut reader)?;
        let layer_count = match version {
            8 => read_u8(&mut reader)?,
            9 => {
                let count = read_u8(&mut reader)?;
                read_u8(&mut reader)?;
                count
            }
            _ => return Err(StorageError::Malformed("sub chunk version")),
        };

        let mut layers = Vec::with_capacity(layer_count as usize);
        for _ in 0..layer_count {
            let bits = (read_u8(&mut reader)? >> 1) as usize;
            let indices = read_indices(&mut reader, bits)?;
            let palette_len = read_u32(&mut reader)? as usize;
            let mut palette = Vec::with_capacity(palette_len);
            for _ in 0..palette_len {
                palette.push(self.read_block(&mut reader)?);
            }
            let mut blocks = [self.air_id; 4096];
            for (block, index) in blocks.iter_mut().zip(indices) {
                *block = *palette.get(index as usize).ok_or(StorageError::Malformed("sub chunk palette index"))?;
            }
            layers.push(blocks);
        }
        Ok(layers)
    }

    fn read_block(&self, reader: &mut &[u8]) -> StorageResult<i32> {
        let start = *reader;
        let tag: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(reader)?;
        let raw = &start[..start.len() - reader.len()];

        let mut ids = self.block_ids.lock().expect("block id cache lock poisoned");
        if let Some(&id) = ids.get(raw) {
            return Ok(id);
        }

        let Some(nbtx::Value::String(name)) = tag.get("name") else {
            return Err(StorageError::Malformed("block name"));
        };
        let states = match tag.get("states") {
            Some(nbtx::Value::Compound(states)) => states.clone(),
            _ => nbtx::Compound::new(),
        };
        let version = match tag.get("version") {
            Some(nbtx::Value::Int(version)) => *version,
            _ => 0,
        };

        let upgraded = upgrade_block_state(&name.to_string(), states, version);
        let id = self.resolve_block(&upgraded);
        ids.insert(raw.to_vec(), id);
        Ok(id)
    }

    fn resolve_block(&self, upgraded: &UpgradedBlockState) -> i32 {
        let exact = HashUtils::hash_block_nbt(&upgraded.name, upgraded.states.clone());
        if self.permutations.contains_key(&exact) {
            return exact;
        }

        if let Some(&default_id) = self.default_block_ids.get(&upgraded.name) {
            if let Some(id) = self.resolve_from_default(default_id, &upgraded.name, &upgraded.states) {
                return id;
            }
            self.unresolved.lock().expect("unresolved block lock poisoned").report_state_fallback(&upgraded.name, &upgraded.states);
            return default_id;
        }

        self.unresolved.lock().expect("unresolved block lock poisoned").report_unknown(&upgraded.name, &upgraded.states);
        self.unknown_id
    }

    fn resolve_from_default(&self, default_id: i32, name: &str, states: &nbtx::Compound) -> Option<i32> {
        let default = self.permutations.get(&default_id)?;
        let mut resolved = default.get_states().clone();

        for (key, value) in states {
            let state_name = key.to_string();
            let Some((definition_key, definition_value)) = resolved.iter().find(|(key, _)| key.as_ref() == state_name.as_str()).map(|(key, value)| (key.clone(), value.clone())) else {
                continue;
            };

            let value = match (&definition_value, value) {
                (BlockState::Bool(_), nbtx::Value::Byte(value)) => Some(BlockState::Bool(*value != 0)),
                (BlockState::Bool(_), nbtx::Value::Int(value)) => Some(BlockState::Bool(*value != 0)),
                (BlockState::Int(_), nbtx::Value::Int(value)) => Some(BlockState::Int(*value)),
                (BlockState::Int(_), nbtx::Value::Byte(value)) => Some(BlockState::Int(i32::from(*value))),
                (BlockState::Enum(_), nbtx::Value::String(value)) => Some(BlockState::from(value.to_string())),
                _ => None,
            };

            if let Some(value) = value {
                resolved.insert(definition_key, value);
            }
        }

        let candidate = HashUtils::hash_block_permutation(name, &resolved);
        self.permutations.contains_key(&candidate).then_some(candidate)
    }
}

fn decode_pending_ticks(data: &[u8]) -> Vec<PendingUpdate> {
    let mut reader = data;
    let Ok(nbtx::Value::Compound(root)) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader) else {
        return Vec::new();
    };
    let current = match root.get("currentTick".as_bytes()) {
        Some(nbtx::Value::Int(tick)) => i64::from(*tick),
        _ => 0,
    };
    let Some(nbtx::Value::List(nbtx::ValueList::Compound(ticks))) = root.get("tickList".as_bytes()) else {
        return Vec::new();
    };
    let int = |tick: &nbtx::Compound, name: &str| match tick.get(name.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    };
    ticks
        .iter()
        .filter_map(|tick| {
            let time = match tick.get("time".as_bytes()) {
                Some(nbtx::Value::Long(time)) => *time,
                _ => return None,
            };
            let lava = match tick.get("blockState".as_bytes()) {
                Some(nbtx::Value::Compound(state)) => match state.get("name".as_bytes()) {
                    Some(nbtx::Value::String(name)) => String::from_utf8_lossy(name.as_ref()).contains("lava"),
                    _ => false,
                },
                _ => false,
            };
            Some(PendingUpdate {
                pos: glam::IVec3::new(int(tick, "x")?, int(tick, "y")?, int(tick, "z")?),
                lava,
                delay: (time - current).max(0) as u64,
            })
        })
        .collect()
}

fn digp_key(dimension: i32, x: i32, z: i32) -> Vec<u8> {
    let mut key = b"digp".to_vec();
    key.extend(x.to_le_bytes());
    key.extend(z.to_le_bytes());
    if dimension != 0 {
        key.extend(dimension.to_le_bytes());
    }
    key
}

fn pending_ticks_key(dimension: i32, x: i32, z: i32) -> Vec<u8> {
    let mut key = b"chorusticks".to_vec();
    key.extend(x.to_le_bytes());
    key.extend(z.to_le_bytes());
    if dimension != 0 {
        key.extend(dimension.to_le_bytes());
    }
    key
}

pub fn rebase_tick(time: i64, saved_at: i64, current_tick: i64) -> i64 {
    current_tick + (time - saved_at).max(0)
}

fn actor_key(id: &[u8]) -> Vec<u8> {
    let mut key = b"actorprefix".to_vec();
    key.extend_from_slice(id);
    key
}

impl LevelStorage {
    pub fn load_entities(&self, dimension: DimensionType, x: i32, z: i32) -> StorageResult<Vec<nbtx::Value>> {
        let Some(ids) = self.get(&digp_key(dimension.id(), x, z))? else { return Ok(Vec::new()) };
        let mut entities = Vec::with_capacity(ids.len() / 8);
        for id in ids.as_chunks::<8>().0 {
            if let Some(data) = self.get(&actor_key(id))? {
                entities.push(nbtx::from_le_bytes(&mut data.as_slice())?);
            }
        }
        Ok(entities)
    }

    pub fn save_entities(&self, dimension: DimensionType, x: i32, z: i32, entities: &[(i64, nbtx::Value)], saved_elsewhere: &std::collections::HashSet<i64>) -> StorageResult<()> {
        let digp = digp_key(dimension.id(), x, z);
        let ids: Vec<[u8; 8]> = entities.iter().map(|(id, _)| id.to_le_bytes()).collect();
        if let Some(old) = self.get(&digp)? {
            let kept = |old_id: &[u8; 8]| ids.contains(old_id) || saved_elsewhere.contains(&i64::from_le_bytes(*old_id));
            for old_id in old.as_chunks::<8>().0.iter().filter(|old_id| !kept(old_id)) {
                self.remove(actor_key(old_id));
            }
        }
        for ((_, nbt), id) in entities.iter().zip(&ids) {
            self.put(actor_key(id), nbtx::to_le_bytes(nbt)?);
        }
        if ids.is_empty() {
            self.remove(digp);
        } else {
            self.put(digp, ids.concat());
        }
        Ok(())
    }
}

fn player_key(uuid: &str) -> Vec<u8> {
    format!("player_server_{uuid}").into_bytes()
}

impl LevelStorage {
    pub fn load_player(&self, uuid: &str) -> StorageResult<Option<PlayerData>> {
        let Some(bytes) = self.get(&player_key(uuid))? else { return Ok(None) };
        let nbt: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice())?;
        PlayerData::from_nbt(&nbt).map(Some).ok_or(StorageError::Malformed("player data"))
    }

    pub fn save_player(&self, uuid: &str, data: &PlayerData) -> StorageResult<()> {
        self.put(player_key(uuid), nbtx::to_le_bytes(&data.to_nbt())?);
        Ok(())
    }
}

fn key(dimension: i32, x: i32, z: i32, tag: u8, index: Option<i8>) -> Vec<u8> {
    let mut key = Vec::with_capacity(14);
    key.extend(x.to_le_bytes());
    key.extend(z.to_le_bytes());
    if dimension != 0 {
        key.extend(dimension.to_le_bytes());
    }
    key.push(tag);
    if let Some(index) = index {
        key.push(index as u8);
    }
    key
}

fn read_u8(reader: &mut &[u8]) -> StorageResult<u8> {
    let mut byte = [0; 1];
    reader.read_exact(&mut byte)?;
    Ok(byte[0])
}

fn read_u32(reader: &mut &[u8]) -> StorageResult<u32> {
    let mut bytes = [0; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_indices(reader: &mut &[u8], bits: usize) -> StorageResult<[u16; 4096]> {
    let mut indices = [0u16; 4096];
    if bits == 0 {
        return Ok(indices);
    }
    if bits > 16 {
        return Err(StorageError::Malformed("bits per block"));
    }
    let per_word = 32 / bits;
    let mask = (1u32 << bits) - 1;
    for word in 0..4096usize.div_ceil(per_word) {
        let packed = read_u32(reader)?;
        for slot in 0..per_word {
            let index = word * per_word + slot;
            if index < 4096 {
                indices[index] = ((packed >> (slot * bits)) & mask) as u16;
            }
        }
    }
    Ok(indices)
}

fn decode_biomes(data: &[u8], count: usize) -> StorageResult<Vec<[i32; 4096]>> {
    let mut reader = data.get(512..).ok_or(StorageError::Malformed("biome heightmap"))?;
    let mut sections: Vec<[i32; 4096]> = Vec::with_capacity(count);
    while sections.len() < count && !reader.is_empty() {
        let bits = (read_u8(&mut reader)? >> 1) as usize;
        if bits == 0x7f {
            sections.push(sections.last().copied().unwrap_or([PLAINS; 4096]));
            continue;
        }
        if bits == 0 {
            sections.push([read_u32(&mut reader)? as i32; 4096]);
            continue;
        }
        let indices = read_indices(&mut reader, bits)?;
        let palette = (0..read_u32(&mut reader)?).map(|_| read_u32(&mut reader).map(|id| id as i32)).collect::<StorageResult<Vec<_>>>()?;
        let mut biomes = [PLAINS; 4096];
        for (biome, index) in biomes.iter_mut().zip(indices) {
            *biome = *palette.get(index as usize).ok_or(StorageError::Malformed("biome palette index"))?;
        }
        sections.push(biomes);
    }
    while sections.len() < count {
        sections.push(sections.last().copied().unwrap_or([PLAINS; 4096]));
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Lcg;
    use chorus_block::r#impl::DEFINITIONS;

    struct TempWorld(PathBuf);

    impl TempWorld {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("chorus-level-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempWorld {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(DEFINITIONS.iter().copied());
        registry
    }

    fn pool(registry: &BlockRegistry, size: usize) -> Vec<i32> {
        let mut ids = registry.get_all_block_ids();
        ids.sort_unstable();
        ids.truncate(size);
        ids
    }

    fn filled_chunk(rng: &mut Lcg, air: i32, blocks: &[i32], biomes: &[i32], x: i32, z: i32) -> Chunk {
        let mut chunk = Chunk::new(x, z, -4, 24, air, 1);
        for _ in 0..3000 {
            let (bx, bz) = (rng.below(16) as u8, rng.below(16) as u8);
            let y = rng.below(384) as i32 - 64;
            let block = blocks[rng.below(blocks.len() as u32) as usize];
            chunk.set_block(bx, y, bz, (rng.below(8) == 0) as usize, block);
        }
        for _ in 0..1500 {
            let y = rng.below(384) as i32 - 64;
            chunk.set_biome(rng.below(16) as u8, y, rng.below(16) as u8, biomes[rng.below(biomes.len() as u32) as usize]);
        }
        chunk
    }

    fn assert_same(loaded: &Chunk, original: &Chunk) {
        assert_eq!((loaded.x, loaded.z), (original.x, original.z));
        assert_eq!(loaded.sub_chunk_count(), original.sub_chunk_count());
        for y in -64..320 {
            for x in 0..16u8 {
                for z in 0..16u8 {
                    for layer in 0..2 {
                        assert_eq!(loaded.get_block(x, y, z, layer), original.get_block(x, y, z, layer), "block {x} {y} {z} layer {layer}");
                    }
                    assert_eq!(loaded.get_biome(x, y, z), original.get_biome(x, y, z), "biome {x} {y} {z}");
                }
            }
        }
    }

    #[test]
    fn a_custom_height_chunk_loads_with_its_definition() {
        let world = TempWorld::new("custom-height");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let definition = DimensionDefinition { min_y: -32, height: 160 };
        let mut chunk = Chunk::new(0, 0, definition.min_sub_chunk_y(), definition.sub_chunk_count(), air, 1);
        chunk.set_block(3, -20, 4, 0, stone);
        chunk.set_block(5, 100, 6, 0, stone);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();
        let loaded = storage.load_chunk(DimensionType::Overworld, definition, 0, 0, 0).unwrap().expect("chunk was saved");
        assert_eq!((loaded.min_sub_chunk_y(), loaded.sub_chunk_count()), (-2, 10));
        assert_eq!(loaded.get_block(3, -20, 4, 0), Some(stone));
        assert_eq!(loaded.get_block(5, 100, 6, 0), Some(stone));
    }

    #[test]
    fn the_chorus_compound_survives_in_the_level_data() {
        let world = TempWorld::new("generator-settings");
        let storage = LevelStorage::open(&world.0, &registry(), 4).unwrap();
        let mut data = LevelData {
            name: "settings".into(),
            seed: 42,
            spawn: IVec3::new(1, 2, 3),
            start_count: 1,
            chorus: nbtx::Compound::from_iter([
                (
                    "generator".into(),
                    nbtx::Value::Compound(nbtx::Compound::from_iter([("preset".into(), nbtx::Value::String("amplified".into()))])),
                ),
                ("extra".into(), nbtx::Value::Int(7)),
            ]),
            state: WorldState::default(),
        };
        storage.write_level_data(&data).unwrap();
        let read = storage.read_level_data().unwrap().unwrap().chorus;
        assert_eq!(read.len(), 2);
        assert!(matches!(read.get("extra".as_bytes()), Some(nbtx::Value::Int(7))));
        assert!(matches!(read.get("generator".as_bytes()), Some(nbtx::Value::Compound(generator)) if generator.len() == 1));

        data.chorus.clear();
        storage.write_level_data(&data).unwrap();
        assert!(storage.read_level_data().unwrap().unwrap().chorus.is_empty());
    }

    #[test]
    fn chunks_survive_a_save_and_load_through_the_database() {
        let world = TempWorld::new("round-trip");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let blocks = pool(&registry, 40);
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let mut rng = Lcg::new(99);

        let originals: Vec<Chunk> = (0..3).map(|i| filled_chunk(&mut rng, air, &blocks, &[1, 2, 7, 39], i, -i)).collect();
        for chunk in &originals {
            storage.save_chunk(DimensionType::Overworld, chunk, 0).unwrap();
        }
        storage.flush_blocking().unwrap();

        for original in &originals {
            let loaded = storage
                .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), original.x, original.z, 0)
                .unwrap()
                .expect("chunk was saved");
            assert_same(&loaded, original);
            assert!(!loaded.is_dirty());
        }
    }

    #[test]
    fn pending_fluid_ticks_survive_a_save_and_load_in_the_vanilla_format() {
        let world = TempWorld::new("pending-ticks");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let water = registry.get_block_id("minecraft:water").unwrap();
        let lava = registry.get_block_id("minecraft:lava").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let mut chunk = Chunk::new(2, -3, -4, 24, air, 1);
        let (water_at, lava_at) = (IVec3::new(35, 20, -40), IVec3::new(37, -50, -41));
        chunk.set_block(3, 20, 8, 0, water);
        chunk.set_block(5, -50, 7, 0, lava);
        chunk.set_fluid_updates(vec![
            crate::fluid::PendingUpdate { pos: water_at, lava: false, delay: 5 },
            crate::fluid::PendingUpdate { pos: lava_at, lava: true, delay: 30 },
        ]);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let raw = storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().expect("the ticks are stored under the vanilla key");
        let mut reader = raw.as_slice();
        let nbtx::Value::Compound(root) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader).unwrap() else {
            panic!("a compound")
        };
        assert!(matches!(root.get("currentTick".as_bytes()), Some(nbtx::Value::Int(_))));
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(list))) = root.get("tickList".as_bytes()) else {
            panic!("a tick list")
        };
        assert_eq!(list.len(), 2);
        let Some(nbtx::Value::Compound(state)) = list[0].get("blockState".as_bytes()) else {
            panic!("a block state")
        };
        assert!(matches!(state.get("name".as_bytes()), Some(nbtx::Value::String(name)) if name.as_slice() == b"minecraft:water"));

        let mut loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3, 0)
            .unwrap()
            .expect("chunk was saved");
        let mut updates = loaded.take_fluid_updates();
        updates.sort_by_key(|update| update.delay);
        assert_eq!(updates.len(), 2);
        assert_eq!((updates[0].pos, updates[0].lava, updates[0].delay), (water_at, false, 5));
        assert_eq!((updates[1].pos, updates[1].lava, updates[1].delay), (lava_at, true, 30));

        chunk.set_fluid_updates(Vec::new());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();
        assert!(storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().is_none());
    }

    #[test]
    fn saved_chunks_are_still_there_after_reopening_the_database() {
        let world = TempWorld::new("reopen");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let blocks = pool(&registry, 12);
        let mut rng = Lcg::new(5);
        let original = filled_chunk(&mut rng, air, &blocks, &[1, 4], 7, 8);

        {
            let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
            storage.save_chunk(DimensionType::Overworld, &original, 0).unwrap();
            storage.flush_blocking().unwrap();
        }

        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 7, 8, 0)
            .unwrap()
            .expect("chunk was saved");
        assert_same(&loaded, &original);
    }

    #[test]
    fn an_empty_chunk_round_trips_as_air() {
        let world = TempWorld::new("empty");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let original = Chunk::new(0, 0, -4, 24, air, 1);
        storage.save_chunk(DimensionType::Overworld, &original, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().unwrap();
        assert_same(&loaded, &original);
        assert_eq!(loaded.highest_non_air_sub_chunk_y_relative(), -4);
    }

    fn block_entity(x: i32, y: i32, z: i32, marker: i32) -> nbtx::Value {
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String("Chest".into()));
        tag.insert("x".into(), nbtx::Value::Int(x));
        tag.insert("y".into(), nbtx::Value::Int(y));
        tag.insert("z".into(), nbtx::Value::Int(z));
        tag.insert("marker".into(), nbtx::Value::Int(marker));
        nbtx::Value::Compound(tag)
    }

    #[test]
    fn block_entities_survive_a_save_and_load_and_can_be_removed() {
        let world = TempWorld::new("block-entities");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(2, -1, -4, 24, air, 1);
        chunk.set_block_entity(33, 70, -9, block_entity(33, 70, -9, 1));
        chunk.set_block_entity(34, -20, -10, block_entity(34, -20, -10, 2));
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let mut loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -1, 0).unwrap().unwrap();
        assert_eq!(loaded.block_entity_at(33, 70, -9), Some(&block_entity(33, 70, -9, 1)));
        assert_eq!(loaded.block_entity_at(34, -20, -10), Some(&block_entity(34, -20, -10, 2)));
        assert_eq!(loaded.block_entity_at(33, 71, -9), None);

        loaded.remove_block_entity(33, 70, -9);
        storage.save_chunk(DimensionType::Overworld, &loaded, 0).unwrap();
        storage.flush_blocking().unwrap();

        let reloaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -1, 0).unwrap().unwrap();
        assert_eq!(reloaded.block_entity_at(33, 70, -9), None);
        assert_eq!(reloaded.block_entities().len(), 1);
    }

    #[test]
    fn a_chunk_that_was_never_saved_loads_as_none() {
        let world = TempWorld::new("missing");
        let storage = LevelStorage::open(&world.0, &registry(), 4).unwrap();
        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 12, 12, 0).unwrap().is_none());
    }

    #[test]
    fn dimensions_keep_their_chunks_apart() {
        let world = TempWorld::new("dimensions");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut blocks = [air; 4096];
        blocks[SubChunk::index(1, 2, 3)] = stone;
        let mut sub_chunks: Vec<SubChunk> = (0..8).map(|_| SubChunk::new(air, 8)).collect();
        sub_chunks[0] = SubChunk::from_layers(&blocks, None, &[8; 4096], air);
        let nether = Chunk::from_sub_chunks(0, 0, 0, sub_chunks, Vec::new());
        storage.save_chunk(DimensionType::Nether, &nether, 0).unwrap();
        storage.flush_blocking().unwrap();

        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().is_none());
        let loaded = storage.load_chunk(DimensionType::Nether, DimensionType::Nether.definition(), 0, 0, 0).unwrap().unwrap();
        assert_eq!(loaded.sub_chunk_count(), 8);
        assert_eq!(loaded.get_block(1, 2, 3, 0), Some(stone));
        assert_eq!(loaded.get_biome(0, 0, 0), Some(8));
    }

    #[test]
    fn a_single_block_placed_in_an_empty_chunk_is_saved() {
        let world = TempWorld::new("single-block");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air, 1);
        chunk.set_block(1, 100, 3, 0, stone);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().unwrap();
        assert_eq!(loaded.get_block(1, 100, 3, 0), Some(stone));
    }

    #[test]
    fn a_sub_chunk_emptied_after_a_save_is_removed_on_the_next_save() {
        let world = TempWorld::new("emptied");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air, 1);
        chunk.set_block(0, 100, 0, 0, stone);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        chunk.set_block(0, 100, 0, 0, air);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().unwrap();
        assert_eq!(loaded.get_block(0, 100, 0, 0), Some(air));
        assert_eq!(loaded.highest_non_air_sub_chunk_y_relative(), -4);
    }

    #[test]
    fn pending_ticks_round_trip_and_rebase_onto_the_current_tick() {
        let world = TempWorld::new("pending-block-ticks");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let sand = registry.get_block_id("minecraft:sand").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(2, -3, -4, 24, air, 1);
        let ticks = vec![
            PendingTick {
                position: [33, 70, -40],
                block_id: sand,
                time: 130,
            },
            PendingTick {
                position: [34, 5, -41],
                block_id: air,
                time: 90,
            },
        ];
        chunk.set_pending_ticks(ticks.clone());
        assert!(chunk.is_dirty());
        storage.save_chunk(DimensionType::Overworld, &chunk, 100).unwrap();
        storage.flush_blocking().unwrap();

        let same_clock = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3, 100).unwrap().unwrap();
        assert_eq!(same_clock.pending_ticks(), [ticks[0], PendingTick { time: 100, ..ticks[1] }]);

        let later_clock = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3, 5000).unwrap().unwrap();
        assert_eq!(later_clock.pending_ticks()[0].time, 5030);
        assert_eq!(later_clock.pending_ticks()[1].time, 5000);
        assert_eq!(later_clock.pending_ticks()[0].block_id, sand);

        chunk.set_pending_ticks(Vec::new());
        storage.save_chunk(DimensionType::Overworld, &chunk, 100).unwrap();
        let cleared = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3, 100).unwrap().unwrap();
        assert!(cleared.pending_ticks().is_empty());
    }

    #[test]
    fn bad_pending_ticks_never_cost_the_chunk() {
        let world = TempWorld::new("bad-pending-ticks");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let sand = registry.get_block_id("minecraft:sand").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air, 1);
        chunk.set_block(1, 10, 1, 0, sand);
        chunk.set_pending_ticks(vec![
            PendingTick {
                position: [1, 10, 1],
                block_id: sand,
                time: 5,
            },
            PendingTick {
                position: [2, 10, 2],
                block_id: i32::MIN,
                time: 6,
            },
        ]);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().unwrap();
        assert_eq!(loaded.pending_ticks().len(), 1);

        storage.put(pending_ticks_key(0, 0, 0), vec![1, 2, 3]);
        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0).unwrap().unwrap();
        assert!(loaded.pending_ticks().is_empty());
        assert_eq!(loaded.get_block(1, 10, 1, 0), Some(sand));
    }

    #[test]
    fn rebase_keeps_the_remaining_delay_and_never_goes_negative() {
        assert_eq!(rebase_tick(130, 100, 1000), 1030);
        assert_eq!(rebase_tick(100, 100, 1000), 1000);
        assert_eq!(rebase_tick(50, 100, 1000), 1000);
    }

    #[test]
    fn read_indices_unpacks_each_width() {
        for bits in [1usize, 2, 3, 4, 5, 6, 8, 16] {
            let per_word = 32 / bits;
            let mut rng = Lcg::new(bits as u64);
            let expected: Vec<u16> = (0..4096).map(|_| rng.below(1 << bits) as u16).collect();
            let mut bytes = Vec::new();
            for chunk in expected.chunks(per_word) {
                let mut word = 0u32;
                for (slot, &value) in chunk.iter().enumerate() {
                    word |= (value as u32) << (slot * bits);
                }
                bytes.extend(word.to_le_bytes());
            }

            let mut reader = bytes.as_slice();
            let indices = read_indices(&mut reader, bits).unwrap();
            assert_eq!(indices.as_slice(), expected.as_slice(), "bits {bits}");
            assert!(reader.is_empty());
        }
    }

    #[test]
    fn read_indices_rejects_impossible_widths_and_short_data() {
        assert!(read_indices(&mut [].as_slice(), 17).is_err());
        assert!(read_indices(&mut [0u8; 8].as_slice(), 4).is_err());
        assert_eq!(read_indices(&mut [].as_slice(), 0).unwrap(), [0u16; 4096]);
    }

    #[test]
    fn decode_biomes_handles_uniform_and_repeated_sections() {
        let mut data = vec![0u8; 512];
        data.push(0);
        data.extend(9u32.to_le_bytes());
        data.push(0x7f << 1);
        let sections = decode_biomes(&data, 2).unwrap();
        assert_eq!(sections[0], [9; 4096]);
        assert_eq!(sections[1], [9; 4096]);
        assert!(decode_biomes(&[0u8; 10], 1).is_err());
    }

    fn palette_nbt(name: &str, version: i32, states: &[(&str, nbtx::Value)]) -> Vec<u8> {
        let mut state_tag = nbtx::Compound::new();
        for (key, value) in states {
            state_tag.insert((*key).into(), value.clone());
        }

        let mut tag = nbtx::Compound::new();
        tag.insert("name".into(), nbtx::Value::String(name.into()));
        tag.insert("states".into(), nbtx::Value::Compound(state_tag));
        tag.insert("version".into(), nbtx::Value::Int(version));
        nbtx::to_le_bytes(&nbtx::Value::Compound(tag)).unwrap()
    }

    fn read_palette_block(storage: &LevelStorage, name: &str, version: i32, states: &[(&str, nbtx::Value)]) -> i32 {
        let bytes = palette_nbt(name, version, states);
        let mut reader = bytes.as_slice();
        storage.read_block(&mut reader).unwrap()
    }

    #[test]
    fn legacy_palette_entries_are_upgraded_before_lookup() {
        let world = TempWorld::new("upgrade-rename");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:tripWire", 0x0112_0A01, &[]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:trip_wire"));
        assert!(registry.get_permutation(id).is_some());
    }

    #[test]
    fn flattened_palette_entries_resolve_to_the_modern_block() {
        let world = TempWorld::new("upgrade-flatten");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:wool", 0x0113_3C00, &[("color", nbtx::Value::String("silver".into()))]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:light_gray_wool"));
    }

    #[test]
    fn upgraded_state_additions_resolve_to_a_registered_permutation() {
        let world = TempWorld::new("upgrade-state-add");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(
            &storage,
            "minecraft:oak_stairs",
            0x0115_1E00,
            &[("upside_down_bit", nbtx::Value::Byte(0)), ("weirdo_direction", nbtx::Value::Int(1))],
        );
        let expected = registry
            .get_block_id_with_states(
                "minecraft:oak_stairs",
                &[("upside_down_bit", false.into()), ("weirdo_direction", 1.into()), ("minecraft:corner", "none".into())],
            )
            .unwrap();
        assert_eq!(id, expected);
    }

    #[test]
    fn unknown_blocks_fall_back_to_the_unknown_block() {
        let world = TempWorld::new("upgrade-unknown");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let unknown = registry.get_block_id("minecraft:unknown").unwrap();

        let id = read_palette_block(&storage, "minecraft:not_a_block", 0x0112_0A01, &[("mystery", nbtx::Value::Int(3))]);
        assert_eq!(id, unknown);
        assert_eq!(registry.get_permutation(id).unwrap().get_identifier(), "minecraft:unknown");
        assert!(storage.unresolved.lock().unwrap().reported_unknown.contains("minecraft:not_a_block"));
    }

    #[test]
    fn upgraded_but_unregistered_blocks_fall_back_to_unknown_instead_of_air() {
        let world = TempWorld::new("upgrade-unregistered");
        let registry = registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:concretePowder", 0x0112_0A01, &[]);
        assert_ne!(id, air);
        assert_eq!(id, registry.get_block_id("minecraft:unknown").unwrap());
    }

    #[test]
    fn renamed_then_flattened_blocks_resolve_to_the_coloured_block() {
        let world = TempWorld::new("upgrade-rename-flatten");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:concretePowder", 0x0112_0A01, &[("color", nbtx::Value::String("white".into()))]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:white_concrete_powder"));
    }

    #[test]
    fn unresolvable_states_fall_back_to_the_default_permutation() {
        let world = TempWorld::new("upgrade-state-fallback");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(
            &storage,
            "minecraft:oak_stairs",
            chorus_core::info::BLOCK_STATE_VERSION,
            &[("upside_down_bit", nbtx::Value::Byte(0)), ("weirdo_direction", nbtx::Value::Int(99))],
        );
        assert_eq!(Some(id), registry.get_block_id("minecraft:oak_stairs"));
        assert!(storage.unresolved.lock().unwrap().reported_state_fallback.contains("minecraft:oak_stairs"));
    }

    #[test]
    fn loading_a_chunk_upgrades_legacy_palette_entries() {
        let world = TempWorld::new("upgrade-chunk-load");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut sub_chunk = vec![SUB_CHUNK_VERSION, 1, 0, 0];
        sub_chunk.extend(1u32.to_le_bytes());
        sub_chunk.extend(palette_nbt("minecraft:tripWire", 0x0112_0A01, &[]));

        storage.put(key(DimensionType::Overworld.id(), 0, 0, TAG_VERSION, None), vec![CHUNK_VERSION]);
        storage.put(key(DimensionType::Overworld.id(), 0, 0, TAG_SUB_CHUNK, Some(0)), sub_chunk);

        let chunk = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0, 0)
            .unwrap()
            .expect("chunk was written");
        assert_eq!(chunk.get_block(0, 0, 0, 0), registry.get_block_id("minecraft:trip_wire"));
    }
}
#[cfg(test)]
#[path = "level_data_tests.rs"]
mod level_data_tests;
