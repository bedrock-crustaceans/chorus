use crate::generator::dimension::Dimension;
use crate::levels::DimensionIndex;
use crate::light::LightTable;
use crate::storage::{LevelData, LevelStorage, StorageResult, spawn_io};
use crate::world_state::WorldState;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::hash::HashUtils;
use chorus_core::config::ChunkSaving;

use bevy_ecs::prelude::{Component, Query};
use bevy_ecs::system::{In, ResMut};

use chorus_core::schedule::{Budget, Scheduler, Wake};
use glam::IVec3;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn};

const IDLE_POLL_WAIT: Duration = Duration::from_micros(500);
const DEFAULT_COMPRESSION_LEVEL: u8 = 6;

pub fn resolve_block_tag(storage: Option<&LevelStorage>, tag: &nbtx::Compound) -> Option<i32> {
    match storage {
        Some(storage) => storage.resolve_block_tag(tag),
        None => match (tag.get("name".as_bytes()), tag.get("states".as_bytes())) {
            (Some(nbtx::Value::String(name)), Some(nbtx::Value::Compound(states))) => Some(HashUtils::hash_block_nbt(&name.to_string(), states.clone())),
            (Some(nbtx::Value::String(name)), _) => Some(HashUtils::hash_block_nbt(&name.to_string(), nbtx::Compound::new())),
            _ => None,
        },
    }
}

pub struct PollGenerationTask;

pub struct ReleaseGenerationTask;

pub struct LightTask;

pub struct DimensionSettings {
    storage: Option<Arc<LevelStorage>>,
    keep_loaded: bool,
    chunk_saving: ChunkSaving,
    chunk_cache: f64,
    retention_budget: f64,
    lookahead: i32,
    current_tick: i64,
    light_table: Option<Arc<LightTable>>,
}

impl DimensionSettings {
    pub fn apply(self, dimension: &mut Dimension) {
        if let Some(storage) = self.storage {
            dimension.set_storage(storage);
        }
        dimension.set_keep_loaded(self.keep_loaded);
        dimension.set_chunk_saving(self.chunk_saving);
        dimension.set_chunk_cache(self.chunk_cache);
        dimension.set_retention_budget(self.retention_budget);
        dimension.set_lookahead(self.lookahead);
        dimension.set_current_tick(self.current_tick);
        if let Some(table) = self.light_table {
            dimension.set_light_table(table);
        }
    }
}

#[derive(Component)]
#[component(on_add = ensure_dimension_index, on_despawn = save_level_in_background)]
#[require(WorldState)]
pub struct Level {
    pub name: String,
    pub seed: i64,
    pub spawn: IVec3,
    pub start_count: i64,
    pub chorus: nbtx::Compound,
    storage: Option<Arc<LevelStorage>>,
    compression_level: u8,
    chunk_saving: ChunkSaving,
    retention_budget: f64,
    lookahead: i32,
    chunk_cache: f64,
    is_new: bool,
    keep_loaded: bool,
    light_table: Option<Arc<LightTable>>,
}

fn ensure_dimension_index(mut world: DeferredWorld, _: HookContext) {
    if !world.contains_resource::<DimensionIndex>() {
        world.commands().init_resource::<DimensionIndex>();
    }
}

fn save_level_in_background(world: DeferredWorld, context: HookContext) {
    let Some(level) = world.get::<Level>(context.entity) else { return };
    let Some(storage) = level.storage.clone() else { return };
    let Some(state) = world.get::<WorldState>(context.entity) else { return };
    let data = level.level_data(state);
    spawn_io(move || {
        if let Err(err) = storage.write_level_data(&data) {
            error!("failed to write level data: {err}");
        }
        storage.schedule_flush();
    });
}

impl Level {
    #[tracing::instrument(name = "level", skip_all)]
    pub fn open(path: impl AsRef<Path>, name: impl Into<String>, seed: i64, registry: &BlockRegistry, compression_level: u8) -> (Self, WorldState) {
        let (path, name) = (path.as_ref(), name.into());
        let storage = match LevelStorage::open(path, registry, compression_level) {
            Ok(storage) => Arc::new(storage),
            Err(err) => {
                error!("failed to open level \"{name}\" at {}, it will not be saved: {err}", path.display());
                return (Self::in_memory(name, seed), WorldState::default());
            }
        };
        let mut level = Self::in_memory(name, seed);
        level.compression_level = compression_level;
        let state = level.load_from(storage, path);
        level.light_table = Some(Arc::new(LightTable::from_registry(registry)));
        (level, state)
    }

    pub fn in_memory(name: impl Into<String>, seed: i64) -> Self {
        Self {
            name: name.into(),
            seed,
            spawn: IVec3::ZERO,
            start_count: 0,
            chorus: nbtx::Compound::new(),
            storage: None,
            compression_level: DEFAULT_COMPRESSION_LEVEL,
            chunk_saving: ChunkSaving::default(),
            retention_budget: 8.0,
            lookahead: 0,
            chunk_cache: 0.0,
            is_new: true,
            keep_loaded: false,
            light_table: None,
        }
    }

    pub fn derive(&self, name: impl Into<String>, storage: Option<Arc<LevelStorage>>) -> (Self, WorldState) {
        let mut level = Self {
            spawn: self.spawn,
            compression_level: self.compression_level,
            chunk_saving: self.chunk_saving,
            retention_budget: self.retention_budget,
            lookahead: self.lookahead,
            chunk_cache: self.chunk_cache,
            light_table: self.light_table.clone(),
            keep_loaded: storage.is_none(),
            ..Self::in_memory(name, self.seed)
        };
        let state = match storage {
            Some(storage) => {
                let path = storage.path().to_path_buf();
                level.load_from(storage, &path)
            }
            None => WorldState::default(),
        };
        (level, state)
    }

    fn load_from(&mut self, storage: Arc<LevelStorage>, path: &Path) -> WorldState {
        let mut state = WorldState::default();
        let stored = storage.read_level_data().unwrap_or_else(|err| {
            warn!("failed to read the level data of \"{}\", starting it over: {err}", self.name);
            None
        });
        if let Some(data) = stored {
            if data.seed != self.seed {
                warn!("\"{}\" was created with seed {}, ignoring seed {}", self.name, data.seed, self.seed);
            }
            info!("loaded \"{}\" from {}", self.name, path.display());
            self.seed = data.seed;
            self.spawn = data.spawn;
            self.start_count = data.start_count;
            self.chorus = data.chorus;
            state = data.state;
            self.is_new = false;
        } else {
            info!("created \"{}\" at {} with seed {}", self.name, path.display(), self.seed);
        }
        self.start_count += 1;
        self.storage = Some(storage);
        state
    }

    pub fn dimension_settings(&self, state: &WorldState) -> DimensionSettings {
        DimensionSettings {
            storage: self.storage.clone(),
            keep_loaded: self.keep_loaded,
            chunk_saving: self.chunk_saving,
            chunk_cache: self.chunk_cache,
            retention_budget: self.retention_budget,
            lookahead: self.lookahead,
            current_tick: state.world_ticks,
            light_table: self.light_table.clone(),
        }
    }

    pub fn light_table(&self) -> Option<&Arc<LightTable>> {
        self.light_table.as_ref()
    }

    pub fn set_light_table(&mut self, table: Arc<LightTable>) {
        self.light_table = Some(table);
    }

    pub fn is_new(&self) -> bool {
        self.is_new
    }

    pub fn set_chunk_saving(&mut self, chunk_saving: ChunkSaving) {
        self.chunk_saving = chunk_saving;
    }

    pub fn set_lookahead(&mut self, lookahead: i32) {
        self.lookahead = lookahead;
    }

    pub fn set_retention_budget(&mut self, budget: f64) {
        self.retention_budget = budget;
    }

    pub fn set_chunk_cache(&mut self, chunk_cache: f64) {
        self.chunk_cache = chunk_cache;
    }

    pub fn chorus_tag(&self, key: &str) -> Option<&nbtx::Value> {
        self.chorus.get(key.as_bytes())
    }

    pub fn set_chorus_tag(&mut self, key: &str, value: nbtx::Value) {
        self.chorus.insert(key.into(), value);
    }

    pub fn storage(&self) -> Option<&Arc<LevelStorage>> {
        self.storage.as_ref()
    }

    pub fn open_storage(&self, path: impl AsRef<Path>, registry: &BlockRegistry) -> StorageResult<Arc<LevelStorage>> {
        Ok(Arc::new(LevelStorage::open(path.as_ref(), registry, self.compression_level)?))
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        resolve_block_tag(self.storage.as_deref(), tag)
    }

    fn level_data(&self, state: &WorldState) -> LevelData {
        LevelData {
            name: self.name.clone(),
            seed: self.seed,
            spawn: self.spawn,
            start_count: self.start_count,
            generator: None,
            chorus: self.chorus.clone(),
            state: *state,
        }
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub fn save_level_data(&self, state: &WorldState) {
        let Some(storage) = &self.storage else { return };
        if let Err(err) = storage.write_level_data(&self.level_data(state)) {
            error!("failed to write level data: {err}");
        }
    }

    pub fn flush_blocking(&self) {
        let Some(storage) = &self.storage else { return };
        if let Err(err) = storage.flush_blocking() {
            error!("failed to write {} to disk: {err}", storage.path().display());
        }
    }

    pub fn queue_poll_generation(mut scheduler: ResMut<Scheduler>) {
        scheduler.wake::<PollGenerationTask>();
        scheduler.wake::<ReleaseGenerationTask>();
    }

    pub fn release_generation(_budget: In<Budget>, mut dimensions: Query<&mut Dimension>) -> Wake {
        let mut more = false;
        for mut dimension in &mut dimensions {
            more |= dimension.release_generated();
        }
        if more { Wake::Now } else { Wake::Done }
    }

    pub fn light_chunks(budget: In<Budget>, mut dimensions: Query<&mut Dimension>) -> Wake {
        let deadline = budget.deadline();
        let mut pending = false;
        for mut dimension in &mut dimensions {
            dimension.update_light(Some(deadline));
            pending |= dimension.has_light_work();
        }
        if pending { Wake::Now } else { Wake::Done }
    }

    pub fn poll_generation(_budget: In<Budget>, mut dimensions: Query<&mut Dimension>, mut scheduler: ResMut<Scheduler>) -> Wake {
        scheduler.wake::<ReleaseGenerationTask>();
        scheduler.wake::<LightTask>();
        let mut progressed = false;
        let mut pending = false;
        for mut dimension in &mut dimensions {
            progressed |= !dimension.tick().is_empty();
            pending |= dimension.has_pending_generation();
        }

        match (progressed, pending) {
            (true, _) => Wake::Now,
            (false, true) => Wake::after(IDLE_POLL_WAIT),
            (false, false) => Wake::Done,
        }
    }
}
