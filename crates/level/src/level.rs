use crate::dimension_type::DimensionType;
use crate::generator::dimension::{Dimension, Generator};
use crate::light::{Light, LightTable, sky_darken, time_of_day};
use crate::storage::{LevelData, LevelStorage, StorageResult};
use crate::world_state::WorldState;
use crate::{BlockUpdated, DimensionId};
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::hash::HashUtils;
use chorus_core::config::ChunkSaving;
use chorus_core::math::BlockPos;

use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Resource;
use bevy_ecs::system::{In, ResMut};

use chorus_core::schedule::{Budget, Scheduler, Wake};
use glam::IVec3;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn};

const IDLE_POLL_WAIT: Duration = Duration::from_micros(500);
const DEFAULT_COMPRESSION_LEVEL: u8 = 6;

pub struct PollGenerationTask;

pub struct ReleaseGenerationTask;

pub struct LightTask;

#[derive(Resource)]
pub struct Level {
    pub name: String,
    pub seed: i64,
    pub spawn: IVec3,
    pub start_count: i64,
    pub chorus: nbtx::Compound,
    world_state: WorldState,
    dimensions: BTreeMap<DimensionId, Dimension>,
    storage: Option<Arc<LevelStorage>>,
    compression_level: u8,
    chunk_saving: ChunkSaving,
    retention_budget: f64,
    lookahead: i32,
    chunk_cache: f64,
    is_new: bool,
    light_table: Option<Arc<LightTable>>,
}

impl Level {
    #[tracing::instrument(name = "level", skip_all)]
    pub fn open(path: impl AsRef<Path>, name: impl Into<String>, seed: i64, registry: &BlockRegistry, compression_level: u8) -> Self {
        let (path, name) = (path.as_ref(), name.into());
        let storage = match LevelStorage::open(path, registry, compression_level) {
            Ok(storage) => Arc::new(storage),
            Err(err) => {
                error!("failed to open level \"{name}\" at {}, it will not be saved: {err}", path.display());
                return Self::in_memory(name, seed);
            }
        };
        let stored = storage.read_level_data().unwrap_or_else(|err| {
            warn!("failed to read the level data of \"{name}\", starting it over: {err}");
            None
        });

        let mut level = Self::in_memory(name, seed);
        if let Some(data) = stored {
            if data.seed != seed {
                warn!("\"{}\" was created with seed {}, ignoring seed {seed}", level.name, data.seed);
            }
            info!("loaded \"{}\" from {}", level.name, path.display());
            level.seed = data.seed;
            level.spawn = data.spawn;
            level.start_count = data.start_count;
            level.chorus = data.chorus;
            level.world_state = data.state;
            level.is_new = false;
        } else {
            info!("created \"{}\" at {} with seed {seed}", level.name, path.display());
        }
        level.start_count += 1;
        level.storage = Some(storage);
        level.compression_level = compression_level;
        level.light_table = Some(Arc::new(LightTable::from_registry(registry)));
        level
    }

    pub fn in_memory(name: impl Into<String>, seed: i64) -> Self {
        Self {
            name: name.into(),
            seed,
            spawn: IVec3::ZERO,
            start_count: 0,
            chorus: nbtx::Compound::new(),
            world_state: WorldState::default(),
            dimensions: BTreeMap::new(),
            storage: None,
            compression_level: DEFAULT_COMPRESSION_LEVEL,
            chunk_saving: ChunkSaving::default(),
            retention_budget: 8.0,
            lookahead: 0,
            chunk_cache: 0.0,
            is_new: true,
            light_table: None,
        }
    }

    pub fn set_light_table(&mut self, table: Arc<LightTable>) {
        for dimension in self.dimensions.values_mut() {
            dimension.set_light_table(table.clone());
        }
        self.light_table = Some(table);
    }

    pub fn light(&self, dim: DimensionId, pos: BlockPos) -> Option<Light> {
        self.dimensions.get(&dim)?.light(pos.into())
    }

    pub fn update_sky_darken(&mut self, state: &WorldState) {
        let time_of_day = time_of_day(state.time);
        for dimension in self.dimensions.values_mut() {
            let darken = if dimension.definition().day_night {
                sky_darken(time_of_day, state.weather.rain_level, state.weather.lightning_level)
            } else {
                0
            };
            dimension.set_sky_darken(darken);
        }
    }

    pub fn apply_light_changes(&mut self) {
        for dimension in self.dimensions.values_mut() {
            dimension.apply_light_changes();
        }
    }

    pub fn world_state(&self) -> &WorldState {
        &self.world_state
    }

    pub fn set_world_state(&mut self, state: WorldState) {
        self.world_state = state;
        for dimension in self.dimensions.values_mut() {
            dimension.set_current_tick(state.world_ticks);
        }
    }

    pub fn is_new(&self) -> bool {
        self.is_new
    }

    pub fn set_chunk_saving(&mut self, chunk_saving: ChunkSaving) {
        self.chunk_saving = chunk_saving;
        for dimension in self.dimensions.values_mut() {
            dimension.set_chunk_saving(chunk_saving);
        }
    }

    pub fn set_lookahead(&mut self, lookahead: i32) {
        self.lookahead = lookahead;
        for dimension in self.dimensions.values_mut() {
            dimension.set_lookahead(lookahead);
        }
    }

    pub fn set_retention_budget(&mut self, budget: f64) {
        self.retention_budget = budget;
        for dimension in self.dimensions.values_mut() {
            dimension.set_retention_budget(budget);
        }
    }

    pub fn set_chunk_cache(&mut self, chunk_cache: f64) {
        self.chunk_cache = chunk_cache;
        for dimension in self.dimensions.values_mut() {
            dimension.set_chunk_cache(chunk_cache);
        }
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

    pub fn storages(&self) -> Vec<&Arc<LevelStorage>> {
        let mut storages: Vec<&Arc<LevelStorage>> = self.storage.iter().collect();
        for storage in self.dimensions.values().filter_map(Dimension::storage) {
            if !storages.iter().any(|known| Arc::ptr_eq(known, storage)) {
                storages.push(storage);
            }
        }
        storages
    }

    pub fn open_world_storage(&self, path: impl AsRef<Path>, registry: &BlockRegistry) -> StorageResult<Arc<LevelStorage>> {
        let path = path.as_ref();
        let storage = LevelStorage::open(path, registry, self.compression_level)?;
        if storage.read_level_data()?.is_none() {
            let name = path.file_name().map_or_else(|| self.name.clone(), |name| name.to_string_lossy().into_owned());
            storage.write_level_data(&LevelData {
                name,
                seed: self.seed,
                spawn: self.spawn,
                start_count: 0,
                generator: None,
                chorus: nbtx::Compound::new(),
                state: WorldState::default(),
            })?;
            info!("created world at {}", path.display());
        }
        Ok(Arc::new(storage))
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        match &self.storage {
            Some(storage) => storage.resolve_block_tag(tag),
            None => match (tag.get("name".as_bytes()), tag.get("states".as_bytes())) {
                (Some(nbtx::Value::String(name)), Some(nbtx::Value::Compound(states))) => Some(HashUtils::hash_block_nbt(&name.to_string(), states.clone())),
                (Some(nbtx::Value::String(name)), _) => Some(HashUtils::hash_block_nbt(&name.to_string(), nbtx::Compound::new())),
                _ => None,
            },
        }
    }

    pub fn insert_dimension<G: Generator>(&mut self, dimension_type: DimensionType, generator: G) -> &mut Dimension {
        self.add_dimension(Dimension::new(dimension_type, generator))
    }

    pub fn add_dimension(&mut self, mut dimension: Dimension) -> &mut Dimension {
        if let Some(storage) = &self.storage {
            dimension = dimension.with_storage(storage.clone());
        }
        dimension.set_chunk_saving(self.chunk_saving);
        dimension.set_retention_budget(self.retention_budget);
        dimension.set_lookahead(self.lookahead);
        dimension.set_chunk_cache(self.chunk_cache);
        dimension.set_current_tick(self.world_state.world_ticks);
        if let Some(table) = &self.light_table {
            dimension.set_light_table(table.clone());
        }
        let id = dimension.id();
        self.remove_dimension(id);
        self.dimensions.entry(id).or_insert(dimension)
    }

    pub fn insert_world<G: Generator>(&mut self, world_id: DimensionId, dimension_type: DimensionType, generator: G, storage: Option<Arc<LevelStorage>>) -> &mut Dimension {
        self.insert_world_in(world_id, Dimension::new(dimension_type, generator), storage)
    }

    pub fn insert_world_in(&mut self, world_id: DimensionId, dimension: Dimension, storage: Option<Arc<LevelStorage>>) -> &mut Dimension {
        let mut dimension = dimension.with_world_id(world_id);
        match storage {
            Some(storage) => {
                dimension = dimension.with_storage(storage);
                dimension.set_chunk_saving(self.chunk_saving);
                dimension.set_chunk_cache(self.chunk_cache);
            }
            None => dimension.set_keep_loaded(true),
        }
        dimension.set_retention_budget(self.retention_budget);
        dimension.set_lookahead(self.lookahead);
        dimension.set_current_tick(self.world_state.world_ticks);
        if let Some(table) = &self.light_table {
            dimension.set_light_table(table.clone());
        }
        self.remove_dimension(world_id);
        self.dimensions.entry(world_id).or_insert(dimension)
    }

    pub fn network_id(&self, world_id: DimensionId) -> Option<i32> {
        self.dimension(world_id).map(Dimension::network_id)
    }

    pub fn network_ids(&self, world_id: DimensionId) -> Option<&[i32]> {
        self.dimension(world_id).map(Dimension::network_ids)
    }

    pub fn remove_dimension(&mut self, id: DimensionId) -> Option<Dimension> {
        let mut dimension = self.dimensions.remove(&id)?;
        let separate = dimension.storage().filter(|storage| !self.storage.as_ref().is_some_and(|own| Arc::ptr_eq(own, storage))).cloned();
        match separate {
            Some(storage) => {
                dimension.write_dirty_chunks();
                if let Err(err) = storage.flush_blocking() {
                    error!("failed to write {} to disk: {err}", storage.path().display());
                }
            }
            None => {
                dimension.save();
            }
        }
        Some(dimension)
    }

    pub fn has_dimension(&self, id: DimensionId) -> bool {
        self.dimensions.contains_key(&id)
    }

    pub fn dimensions(&self) -> impl Iterator<Item = &Dimension> {
        self.dimensions.values()
    }

    pub fn dimensions_mut(&mut self) -> impl Iterator<Item = &mut Dimension> {
        self.dimensions.values_mut()
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub fn save_level_data(&self) {
        let Some(storage) = &self.storage else { return };
        let data = LevelData {
            name: self.name.clone(),
            seed: self.seed,
            spawn: self.spawn,
            start_count: self.start_count,
            generator: None,
            chorus: self.chorus.clone(),
            state: self.world_state,
        };
        if let Err(err) = storage.write_level_data(&data) {
            error!("failed to write level data: {err}");
        }
    }

    pub fn queue_poll_generation(mut scheduler: ResMut<Scheduler>) {
        scheduler.wake::<PollGenerationTask>();
        scheduler.wake::<ReleaseGenerationTask>();
    }

    pub fn release_generation(_budget: In<Budget>, mut level: ResMut<Level>) -> Wake {
        let mut more = false;
        for dimension in level.dimensions.values_mut() {
            more |= dimension.release_generated();
        }
        if more { Wake::Now } else { Wake::Done }
    }

    pub fn light_chunks(budget: In<Budget>, mut level: ResMut<Level>) -> Wake {
        let deadline = budget.deadline();
        let mut pending = false;
        for dimension in level.dimensions.values_mut() {
            dimension.update_light(Some(deadline));
            pending |= dimension.has_light_work();
        }
        if pending { Wake::Now } else { Wake::Done }
    }

    pub fn poll_generation(_budget: In<Budget>, mut level: ResMut<Level>, mut scheduler: ResMut<Scheduler>) -> Wake {
        scheduler.wake::<ReleaseGenerationTask>();
        scheduler.wake::<LightTask>();
        let mut progressed = false;
        let mut pending = false;
        for dimension in level.dimensions.values_mut() {
            progressed |= !dimension.tick().is_empty();
            pending |= dimension.has_pending_generation();
        }

        match (progressed, pending) {
            (true, _) => Wake::Now,
            (false, true) => Wake::after(IDLE_POLL_WAIT),
            (false, false) => Wake::Done,
        }
    }

    pub fn save(&mut self) -> usize {
        let saved = self.dimensions.values_mut().map(Dimension::save).sum();
        self.save_level_data();
        saved
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub fn save_blocking(&mut self) -> usize {
        let saved = self.save();
        for storage in self.storages() {
            if let Err(err) = storage.flush_blocking() {
                error!("failed to write {} to disk: {err}", storage.path().display());
            }
        }
        saved
    }

    pub fn unsaved_count(&self) -> usize {
        self.dimensions.values().map(Dimension::unsaved_count).sum()
    }

    pub fn dimension(&self, id: DimensionId) -> Option<&Dimension> {
        self.dimensions.get(&id)
    }

    pub fn set_tick_areas(&mut self, centres: &HashMap<DimensionId, Vec<(i32, i32)>>, distance: i32) {
        for dimension in self.dimensions.values_mut() {
            dimension.set_tick_area(centres.get(&dimension.id()).map_or(&[], Vec::as_slice), distance);
        }
    }

    pub fn dimension_mut(&mut self, id: DimensionId) -> Option<&mut Dimension> {
        self.dimensions.get_mut(&id)
    }

    pub fn overworld(&self) -> &Dimension {
        self.dimensions.get(&DimensionId(0)).expect("overworld dimension not initialised")
    }

    pub fn overworld_mut(&mut self) -> &mut Dimension {
        self.dimensions.get_mut(&DimensionId(0)).expect("overworld dimension not initialised")
    }

    pub fn get_block(&self, dim: DimensionId, pos: BlockPos, layer: usize) -> Option<BlockId> {
        self.dimension(dim)?.get_block(pos, layer)
    }

    pub fn get_block_entity(&self, dim: DimensionId, pos: BlockPos) -> Option<&nbtx::Value> {
        self.dimension(dim)?.get_block_entity(pos)
    }

    pub fn set_block_entity(&mut self, dim: DimensionId, pos: BlockPos, data: nbtx::Value) -> bool {
        self.dimension_mut(dim).is_some_and(|dimension| dimension.set_block_entity(pos, data))
    }

    pub fn remove_block_entity(&mut self, dim: DimensionId, pos: BlockPos) -> bool {
        self.dimension_mut(dim).is_some_and(|dimension| dimension.remove_block_entity(pos))
    }

    pub fn set_block_keeping_entity(&mut self, dim: DimensionId, pos: BlockPos, layer: usize, block: BlockId, writer: &mut MessageWriter<BlockUpdated>) -> bool {
        let entity = self.get_block_entity(dim, pos).cloned();
        let changed = self.set_block(dim, pos, layer, block, writer);
        if changed && let Some(entity) = entity {
            self.set_block_entity(dim, pos, entity);
        }
        changed
    }

    pub fn set_block(&mut self, dim: DimensionId, pos: BlockPos, layer: usize, block: BlockId, writer: &mut MessageWriter<BlockUpdated>) -> bool {
        let changed = match self.dimension_mut(dim) {
            Some(d) => d.set_block(pos, layer, block),
            None => return false,
        };
        if changed {
            writer.write(BlockUpdated { dimension: dim, pos, layer, block });
        }
        changed
    }
}
