use std::collections::{HashMap, HashSet, VecDeque};
use std::num::NonZeroUsize;
use std::sync::Arc;

use tracing::{error, warn};

use crate::DimensionId;
use crate::block_entity::{BlockEntityIndex, StoredBlockEntities};
use crate::block_tick::WriteLog;
use crate::chunk::BlockEntity;
use crate::chunk::Chunk;
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use crate::generator::engine::{Engine, Immediate, LocateJob, Located};
use crate::generator::error::PhaseFailure;
use crate::generator::phase::Phase;
use crate::level::Level;
use crate::levels::{DimensionIndex, InLevel};
use crate::light::{Chunks, Light, LightEngine, LightTable};
use crate::storage::{LoadResult, StorageHandle};
use crate::tick::ChunkPos;
use crate::tick::{PendingTick, TickArea, TickRegion, TickScheduler};
use crate::tick_world::{BlockSwap, BlockSwaps, Gate, TickChange, block_in, chunk_is_tickable};
use crate::world_state::WorldState;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::Component;
use bevy_ecs::world::DeferredWorld;
use chorus_block::BlockId;
use chorus_block::tick::DimensionInfo;
use chorus_block::tick::TickQueue;
use chorus_core::config::ChunkSaving;
use chorus_core::math::BlockPos;
use crossbeam_channel::{Receiver, Sender};
use rustc_hash::FxHashSet;

const MAX_CHUNK_EVENTS: usize = 65536;
const MAX_FAILED_SAVES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkEvent {
    Loaded(i32, i32),
    Unloaded(i32, i32),
}

pub struct UnloadReport {
    pub unloaded: usize,
    pub saved: usize,
    pub remaining: usize,
}

pub trait Generator: Send + Sync + Sized + 'static {
    type Terminal: Phase<Self, Output = Chunk>;

    fn locate_structure(&self, _name: &str, _from: (i32, i32), _radius: i32) -> Option<(i32, i32)> {
        None
    }

    fn locate_job(self: &Arc<Self>, name: &str, from: (i32, i32), radius: i32) -> Option<Box<dyn LocateJob<Self>>> {
        Some(Box::new(Immediate(self.locate_structure(name, from, radius).map(|(x, z)| Located { x, z, y: None, position: None }))))
    }
}

#[derive(Clone, Debug, Default)]
pub struct GenerationStats {
    pub tasks: usize,
    pub waiting: usize,
    pub discarded: usize,
    pub completed: usize,
    pub retained: Vec<(&'static str, usize)>,
    pub started: Vec<(&'static str, u64)>,
}

pub trait WorldGenerator: Send + Sync {
    fn request_chunk(&mut self, x: i32, z: i32);
    fn set_focus(&mut self, focus: &[(i32, i32)], radius: i32);
    fn cancel_chunk(&mut self, x: i32, z: i32);
    fn tick(&mut self) -> Vec<(i32, i32, Result<Chunk, Arc<PhaseFailure>>)>;
    fn has_pending_work(&self) -> bool;
    fn release(&mut self) -> bool {
        false
    }
    fn retention_report(&self) -> String {
        String::new()
    }
    fn stats(&self) -> GenerationStats {
        GenerationStats::default()
    }
    fn retention_sizes(&self) -> Vec<crate::generator::engine::RetentionSize> {
        Vec::new()
    }
    fn set_retention_budget(&mut self, _budget: f64) {}
    fn set_lookahead(&mut self, _lookahead: i32) {}
    fn start_locate(&mut self, _name: &str, _from: (i32, i32), _radius: i32) -> Option<u64> {
        None
    }

    fn take_located(&mut self) -> Vec<(u64, Option<Located>)> {
        Vec::new()
    }

    #[cfg(feature = "debug")]
    fn debug_graph(&self) -> Option<&dyn crate::generator::debug::DebugGraph> {
        None
    }
}

/// Without it, no brightness is known in the dimension and block changes cost less.
#[derive(Component, Clone, Copy, Debug, Default)]
#[component(on_insert = start_lighting, on_remove = stop_lighting)]
pub struct Lighting;

fn start_lighting(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut dimension) = world.get_mut::<Dimension>(context.entity) {
        dimension.set_lighting(true);
    }
}

fn stop_lighting(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut dimension) = world.get_mut::<Dimension>(context.entity) {
        dimension.set_lighting(false);
    }
}

#[derive(Component)]
#[require(BlockEntityIndex, Lighting)]
#[component(on_insert = join_level, on_discard = unindex_dimension, on_despawn = save_on_despawn)]
pub struct Dimension {
    pub dimension_type: DimensionType,
    definition: DimensionDefinition,
    network_ids: Vec<i32>,
    world_id: DimensionId,
    keep_loaded: bool,
    generator: Box<dyn WorldGenerator>,
    chunks: Chunks,
    info: DimensionInfo,
    ticks: TickScheduler,
    random_ticks: TickScheduler,
    unpruned: Vec<(i32, i32)>,
    prune_generated_ticks: bool,
    tick_changes: Vec<TickChange>,
    block_swaps: BlockSwaps,
    area: TickArea,
    storage: Option<Arc<StorageHandle>>,
    chunk_saving: ChunkSaving,
    persist: HashSet<(i32, i32)>,
    available: Vec<(i32, i32)>,
    unloaded: Vec<(i32, i32)>,
    current_tick: i64,
    loading: HashSet<(i32, i32)>,
    cancelled: HashSet<(i32, i32)>,
    loads: (Sender<LoadResult>, Receiver<LoadResult>),
    cold: HashMap<(i32, i32), (Arc<Chunk>, Vec<PendingTick>)>,
    cold_order: VecDeque<(i32, i32)>,
    cold_capacity: usize,
    chunk_cache: f64,
    events: Vec<ChunkEvent>,
    events_base: u64,
    failed_saves: HashSet<(i32, i32)>,
    light: Option<LightEngine>,
    light_table: Option<Arc<LightTable>>,
    lighting: bool,
    sky_darken: u8,
}

fn join_level(mut world: DeferredWorld, context: HookContext) {
    let entity = context.entity;
    let settings = world
        .get::<InLevel>(entity)
        .and_then(|in_level| Some(world.get::<Level>(in_level.0)?.dimension_settings(world.get::<WorldState>(in_level.0)?)));
    let Some(mut dimension) = world.get_mut::<Dimension>(entity) else { return };
    if let Some(settings) = settings {
        settings.apply(&mut dimension);
    }
    let id = dimension.id();
    let replaced = match world.get_resource_mut::<DimensionIndex>() {
        Some(mut index) => index.insert(id, entity),
        None => {
            world.commands().queue(move |world: &mut bevy_ecs::world::World| {
                world.get_resource_or_init::<DimensionIndex>().insert(id, entity);
            });
            None
        }
    };
    if let Some(replaced) = replaced {
        warn!("dimension {id} was spawned again, replacing the one before it");
        world.commands().entity(replaced).despawn();
    }
}

fn save_on_despawn(mut world: DeferredWorld, context: HookContext) {
    let stored = crate::block_entity::stored_on_despawn(&mut world, context.entity);
    if let Some(dimension) = world.get::<Dimension>(context.entity) {
        dimension.save_dirty_chunks(&stored);
    }
}

fn unindex_dimension(mut world: DeferredWorld, context: HookContext) {
    let Some(id) = world.get::<Dimension>(context.entity).map(Dimension::id) else { return };
    world.resource_mut::<DimensionIndex>().remove(id, context.entity);
}

impl Dimension {
    pub fn new<G: Generator>(dimension_type: DimensionType, generator: G) -> Self {
        Self::with_definition(dimension_type, dimension_type.definition(), generator)
    }

    pub fn with_definition<G: Generator>(dimension_type: DimensionType, definition: DimensionDefinition, generator: G) -> Self {
        Self {
            dimension_type,
            definition,
            network_ids: vec![dimension_type.id()],
            world_id: DimensionId::from(dimension_type),
            keep_loaded: false,
            generator: Box::new(Engine::new(generator)),
            chunks: Chunks::default(),
            info: DimensionInfo::new(dimension_type.id(), definition.min_y, definition.height).ultrawarm(definition.ultrawarm),
            ticks: TickScheduler::new(),
            random_ticks: TickScheduler::for_queue(TickQueue::Random),
            unpruned: Vec::new(),
            prune_generated_ticks: true,
            tick_changes: Vec::new(),
            block_swaps: BlockSwaps::default(),
            area: TickArea::default(),
            storage: None,
            chunk_saving: ChunkSaving::default(),
            persist: HashSet::new(),
            available: Vec::new(),
            unloaded: Vec::new(),
            current_tick: 0,
            loading: HashSet::new(),
            cancelled: HashSet::new(),
            loads: crossbeam_channel::unbounded(),
            cold: HashMap::new(),
            cold_order: VecDeque::new(),
            cold_capacity: 0,
            chunk_cache: 0.0,
            events: Vec::new(),
            events_base: 0,
            failed_saves: HashSet::new(),
            light: None,
            light_table: None,
            lighting: true,
            sky_darken: 0,
        }
    }

    pub fn set_sky_darken(&mut self, sky_darken: u8) {
        self.sky_darken = sky_darken;
    }

    pub fn raw_brightness(&self, pos: glam::IVec3) -> Option<u8> {
        self.raw_brightness_with_darken(pos, self.sky_darken)
    }

    pub fn raw_brightness_with_darken(&self, pos: glam::IVec3, sky_darken: u8) -> Option<u8> {
        self.light.as_ref()?.raw_brightness(&self.chunks, pos, sky_darken)
    }

    pub(crate) fn raw_brightness_over(&self, pos: glam::IVec3, block: impl Fn(usize) -> Option<i32>) -> Option<u8> {
        let loaded = self.chunks.contains_key(&(pos.x >> 4, pos.z >> 4));
        self.light.as_ref()?.raw_brightness_over(loaded, pos, self.sky_darken, block)
    }

    pub fn set_light_table(&mut self, table: Arc<LightTable>) {
        self.light_table = Some(table);
        self.relight();
    }

    fn set_lighting(&mut self, lighting: bool) {
        if self.lighting != lighting {
            self.lighting = lighting;
            self.relight();
        }
    }

    fn relight(&mut self) {
        let table = self.light_table.as_ref().filter(|_| self.lighting);
        self.light = table.map(|table| {
            let definition = self.definition;
            let mut engine = LightEngine::new(table.clone(), definition.sky_light, definition.min_y, definition.height);
            for &position in self.chunks.keys() {
                engine.queue_chunk(position);
            }
            engine
        });
    }

    pub fn light_table(&self) -> Option<&Arc<LightTable>> {
        self.light_table.as_ref()
    }

    pub fn light(&self, pos: glam::IVec3) -> Option<Light> {
        self.light.as_ref()?.light(pos)
    }

    pub fn has_light_work(&self) -> bool {
        self.light.as_ref().is_some_and(LightEngine::has_work)
    }

    pub fn apply_light_changes(&mut self) {
        if let Some(light) = &mut self.light {
            light.apply_changes(&self.chunks);
        }
    }

    pub fn update_light(&mut self, deadline: Option<std::time::Instant>) -> usize {
        match &mut self.light {
            Some(light) => light.light_pending(&self.chunks, deadline),
            None => 0,
        }
    }

    pub fn light_memory(&self) -> usize {
        self.light.as_ref().map_or(0, LightEngine::allocated_bytes)
    }

    fn queue_light(&mut self, position: (i32, i32)) {
        if let Some(light) = &mut self.light {
            light.queue_chunk(position);
        }
    }

    fn record_light_changes(&mut self) {
        if let Some(light) = &mut self.light {
            for change in &self.tick_changes {
                light.block_changed(change.pos);
            }
        }
    }

    pub fn definition(&self) -> DimensionDefinition {
        self.definition
    }

    pub fn info(&self) -> &DimensionInfo {
        &self.info
    }

    pub fn without_tick_pruning(mut self) -> Self {
        self.prune_generated_ticks = false;
        self
    }

    pub fn with_network_ids(mut self, network_ids: impl IntoIterator<Item = i32>) -> Self {
        let network_ids: Vec<i32> = network_ids.into_iter().collect();
        if !network_ids.is_empty() {
            self.network_ids = network_ids;
        }
        self
    }

    pub fn with_world_id(mut self, world_id: DimensionId) -> Self {
        self.world_id = world_id;
        self
    }

    pub fn set_keep_loaded(&mut self, keep_loaded: bool) {
        self.keep_loaded = keep_loaded;
    }

    pub fn with_storage(mut self, storage: Arc<StorageHandle>) -> Self {
        self.storage = Some(storage);
        self
    }

    pub fn set_storage(&mut self, storage: Arc<StorageHandle>) {
        self.storage = Some(storage);
    }

    pub fn storage(&self) -> Option<&Arc<StorageHandle>> {
        self.storage.as_ref()
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        crate::level::resolve_block_tag(self.storage.as_deref(), tag)
    }

    pub fn set_current_tick(&mut self, tick: i64) {
        self.current_tick = tick;
    }

    fn record(&mut self, event: ChunkEvent) {
        if self.events.len() >= MAX_CHUNK_EVENTS {
            let drop = self.events.len() / 2;
            self.events.drain(..drop);
            self.events_base += drop as u64;
        }
        self.events.push(event);
    }

    pub fn chunk_event_cursor(&self) -> u64 {
        self.events_base + self.events.len() as u64
    }

    pub fn chunk_events_since(&self, cursor: u64) -> Option<&[ChunkEvent]> {
        let start = usize::try_from(cursor.checked_sub(self.events_base)?).ok()?;
        self.events.get(start..)
    }

    pub fn set_chunk_saving(&mut self, chunk_saving: ChunkSaving) {
        self.chunk_saving = chunk_saving;
    }

    /// Keeps chunks that left every focus's view for a while, up to this multiple of the chunks in view, so one that is walked back to does not generate again.
    pub fn set_chunk_cache(&mut self, chunk_cache: f64) {
        self.chunk_cache = chunk_cache.max(0.0);
    }

    pub fn start_locate(&mut self, name: &str, from: (i32, i32), radius: i32) -> Option<u64> {
        self.generator.start_locate(name, from, radius)
    }

    pub fn take_located(&mut self) -> Vec<(u64, Option<Located>)> {
        self.generator.take_located()
    }

    pub fn cached_count(&self) -> usize {
        self.cold.len()
    }

    fn keep_cold(&mut self, position: (i32, i32), chunk: Arc<Chunk>, ticks: Vec<PendingTick>) {
        if self.cold.insert(position, (chunk, ticks)).is_none() {
            self.cold_order.push_back(position);
        }
        self.trim_cold();
    }

    fn trim_cold(&mut self) {
        while self.cold.len() > self.cold_capacity {
            let Some(oldest) = self.cold_order.pop_front() else { break };
            self.cold.remove(&oldest);
        }
    }

    pub fn persist_chunk(&mut self, x: i32, z: i32) {
        if self.storage.is_some() {
            if let Some(chunk) = self.chunks.get_mut(&(x, z)) {
                Arc::make_mut(chunk).mark_dirty();
            } else {
                self.persist.insert((x, z));
            }
        }
        self.request_chunk(x, z);
    }

    pub fn has_available(&self) -> bool {
        !self.available.is_empty()
    }

    pub fn has_unloaded(&self) -> bool {
        !self.unloaded.is_empty()
    }

    pub fn take_available(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.available)
    }

    pub fn take_unloaded(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.unloaded)
    }

    pub fn is_persistent(&self) -> bool {
        self.storage.is_some()
    }

    pub fn unsaved_count(&self) -> usize {
        if self.storage.is_none() {
            return 0;
        }
        self.chunks.values().filter(|chunk| chunk.is_dirty()).count()
    }

    pub fn save(&mut self, stored: &StoredBlockEntities) -> usize {
        self.write_dirty_chunks(stored)
    }

    pub fn dirty_chunks(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.chunks.iter().filter(|(_, chunk)| chunk.is_dirty()).map(|(&position, _)| position)
    }

    pub fn save_dirty_chunks(&self, stored: &StoredBlockEntities) {
        let Some(storage) = &self.storage else { return };
        for (&position, chunk) in self.chunks.iter().filter(|(_, chunk)| chunk.is_dirty()) {
            let entities = stored.get(&position).map_or(&[][..], Vec::as_slice);
            if let Err(err) = storage.save_chunk_with_ticks(self.dimension_type, chunk, entities, &self.snapshot_ticks(position), self.current_tick) {
                error!("failed to save chunk ({}, {}) in {}: {err}", chunk.x, chunk.z, self.name());
            }
        }
    }

    pub fn write_dirty_chunks(&mut self, stored: &StoredBlockEntities) -> usize {
        let dirty: Vec<(i32, i32)> = self.dirty_chunks().collect();
        dirty
            .into_iter()
            .filter(|&position| {
                let ticks = self.snapshot_ticks(position);
                self.save_chunk_with_ticks(position, stored.get(&position).map_or(&[], Vec::as_slice), &ticks)
            })
            .count()
    }

    fn save_chunk_with_ticks(&mut self, position: (i32, i32), entities: &[BlockEntity], ticks: &[PendingTick]) -> bool {
        let (Some(storage), Some(chunk)) = (&self.storage, self.chunks.get_mut(&position)) else {
            return false;
        };
        match storage.save_chunk_with_ticks(self.dimension_type, chunk, entities, ticks, self.current_tick) {
            Ok(()) => {
                let chunk = Arc::make_mut(chunk);
                chunk.mark_saved();
                chunk.mark_stored();
                self.failed_saves.remove(&position);
                true
            }
            Err(err) => {
                if self.failed_saves.len() < MAX_FAILED_SAVES && self.failed_saves.insert(position) {
                    error!("failed to save chunk ({}, {}) in {}, keeping it loaded: {err}", position.0, position.1, self.name());
                }
                false
            }
        }
    }

    pub fn id(&self) -> DimensionId {
        self.world_id
    }

    pub fn network_id(&self) -> i32 {
        self.network_ids[0]
    }

    pub fn network_ids(&self) -> &[i32] {
        &self.network_ids
    }

    pub fn name(&self) -> &'static str {
        self.dimension_type.name()
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn request_chunk(&mut self, x: i32, z: i32) {
        if self.chunks.contains_key(&(x, z)) {
            return;
        }
        if let Some((chunk, ticks)) = self.cold.remove(&(x, z)) {
            self.cold_order.retain(|&position| position != (x, z));
            if self.loading.insert((x, z)) {
                let mut chunk = Arc::unwrap_or_clone(chunk);
                chunk.set_pending_ticks(ticks);
                let _ = self.loads.0.send((x, z, Ok(Some(chunk))));
            }
            return;
        }
        let Some(storage) = &self.storage else {
            self.generator.request_chunk(x, z);
            return;
        };
        self.cancelled.remove(&(x, z));
        if !self.loading.insert((x, z)) {
            return;
        }
        storage.request_chunk(self.dimension_type, self.definition, x, z, self.loads.0.clone());
    }

    pub fn request_chunks(&mut self, positions: &[(i32, i32)]) {
        for &(x, z) in positions {
            self.request_chunk(x, z);
        }
    }

    pub fn set_focus(&mut self, focus: &[(i32, i32)], radius: i32, held: usize) {
        self.cold_capacity = (self.chunk_cache * held as f64) as usize;
        self.trim_cold();
        self.generator.set_focus(focus, radius);
    }

    pub fn cancel_chunks(&mut self, positions: &[(i32, i32)]) {
        for &(x, z) in positions {
            if self.loading.contains(&(x, z)) {
                self.cancelled.insert((x, z));
            } else if !self.chunks.contains_key(&(x, z)) {
                self.generator.cancel_chunk(x, z);
            }
        }
    }

    pub fn tick(&mut self) -> Vec<(i32, i32)> {
        let mut generated = Vec::new();
        while let Ok((x, z, result)) = self.loads.1.try_recv() {
            self.loading.remove(&(x, z));
            let cancelled = self.cancelled.remove(&(x, z));
            match result {
                Ok(Some(mut chunk)) => {
                    if let std::collections::hash_map::Entry::Vacant(entry) = self.chunks.entry((x, z)) {
                        attach_ticks(&mut self.ticks, &mut self.random_ticks, chunk.take_pending_ticks());
                        chunk.mark_stored();
                        entry.insert(Arc::new(chunk));
                        self.record(ChunkEvent::Loaded(x, z));
                        self.queue_light((x, z));
                    }
                    self.persist.remove(&(x, z));
                    generated.push((x, z));
                }
                Ok(None) if !cancelled => self.generator.request_chunk(x, z),
                Ok(None) => {}
                Err(err) => {
                    warn!("failed to load chunk ({x}, {z}) in {}, regenerating it: {err}", self.name());
                    if !cancelled {
                        self.generator.request_chunk(x, z);
                    }
                }
            }
        }
        for (x, z, result) in self.generator.tick() {
            match result {
                Ok(mut chunk) => {
                    attach_ticks(&mut self.ticks, &mut self.random_ticks, chunk.take_pending_ticks());
                    if self.prune_generated_ticks {
                        self.unpruned.push((x, z));
                    }
                    chunk.mark_saved();
                    if self.persist.remove(&(x, z)) || self.chunk_saving == ChunkSaving::All {
                        chunk.mark_dirty();
                    }
                    self.chunks.insert((x, z), Arc::new(chunk));
                    self.record(ChunkEvent::Loaded(x, z));
                    self.queue_light((x, z));
                    generated.push((x, z));
                }
                Err(failure) => error!("failed to generate chunk ({x}, {z}) in {}: {failure}", self.name()),
            }
        }
        self.available.extend(generated.iter().copied());
        generated
    }

    pub fn unload_chunks(&mut self, keep: impl Fn(i32, i32) -> bool, stored: &mut StoredBlockEntities) -> usize {
        let mut candidates: HashSet<(i32, i32)> = self.chunks.keys().copied().collect();
        self.unload_candidates(&mut candidates, keep, usize::MAX, stored).unloaded
    }

    pub fn unload_candidates(&mut self, candidates: &mut HashSet<(i32, i32)>, keep: impl Fn(i32, i32) -> bool, max_saves: usize, stored: &mut StoredBlockEntities) -> UnloadReport {
        if self.keep_loaded {
            return UnloadReport { unloaded: 0, saved: 0, remaining: 0 };
        }
        let persistent = self.storage.is_some();
        let mut report = UnloadReport { unloaded: 0, saved: 0, remaining: 0 };
        let pending: Vec<(i32, i32)> = candidates.iter().copied().collect();
        for position in pending {
            let Some(chunk) = self.chunks.get(&position) else {
                candidates.remove(&position);
                continue;
            };
            if keep(position.0, position.1) || (!persistent && chunk.is_dirty()) {
                candidates.remove(&position);
                continue;
            }
            if chunk.is_dirty() && report.saved >= max_saves {
                report.remaining += 1;
                continue;
            }
            let ticks = self.snapshot_ticks(position);
            if let Some(entities) = stored.remove(&position)
                && let Some(chunk) = self.chunks.get_mut(&position)
            {
                Arc::make_mut(chunk).put_block_entities(entities);
            }
            if self.chunks[&position].is_dirty() {
                report.saved += 1;
                if !self.save_chunk_with_ticks(position, &[], &ticks) {
                    candidates.remove(&position);
                    continue;
                }
            }
            candidates.remove(&position);
            if let Some(chunk) = self.chunks.remove(&position) {
                self.keep_cold(position, chunk, ticks);
            }
            self.ticks.drop_chunk(position);
            self.random_ticks.drop_chunk(position);
            if let Some(light) = &mut self.light {
                light.drop_chunk(position);
            }
            self.failed_saves.remove(&position);
            self.unloaded.push(position);
            self.record(ChunkEvent::Unloaded(position.0, position.1));
            report.unloaded += 1;
        }
        report
    }

    pub fn retention_report(&self) -> String {
        self.generator.retention_report()
    }

    pub fn retention_sizes(&self) -> Vec<crate::generator::engine::RetentionSize> {
        self.generator.retention_sizes()
    }

    pub fn set_retention_budget(&mut self, budget: f64) {
        self.generator.set_retention_budget(budget);
    }

    pub fn set_lookahead(&mut self, lookahead: i32) {
        self.generator.set_lookahead(lookahead);
    }

    pub fn generation_stats(&self) -> GenerationStats {
        self.generator.stats()
    }

    #[cfg(feature = "debug")]
    pub fn debug_graph(&self) -> Option<&dyn crate::generator::debug::DebugGraph> {
        self.generator.debug_graph()
    }

    pub fn release_generated(&mut self) -> bool {
        self.generator.release()
    }

    pub fn has_pending_generation(&self) -> bool {
        self.generator.has_pending_work() || !self.loading.is_empty()
    }

    pub(crate) fn raw_block(&self, pos: glam::IVec3, layer: usize) -> Option<i32> {
        block_in(&self.chunks, pos, layer)
    }

    fn queue(&self, queue: TickQueue) -> &TickScheduler {
        match queue {
            TickQueue::Scheduled => &self.ticks,
            TickQueue::Random => &self.random_ticks,
        }
    }

    fn queue_mut(&mut self, queue: TickQueue) -> &mut TickScheduler {
        match queue {
            TickQueue::Scheduled => &mut self.ticks,
            TickQueue::Random => &mut self.random_ticks,
        }
    }

    fn snapshot_ticks(&self, position: ChunkPos) -> Vec<PendingTick> {
        let mut ticks = self.ticks.snapshot_chunk(position);
        ticks.extend(self.random_ticks.snapshot_chunk(position));
        ticks
    }

    pub fn is_queued(&self, queue: TickQueue, pos: glam::IVec3, block: Option<i32>) -> bool {
        self.queue(queue).is_scheduled_block(pos, block)
    }

    pub(crate) fn is_queued_at(&self, queue: TickQueue, pos: glam::IVec3, delay: u64, matches: impl Fn(Option<i32>) -> bool) -> bool {
        self.queue(queue).is_scheduled_at(pos, delay, matches)
    }

    pub(crate) fn take_due_ticks(&mut self, queue: TickQueue, chunk: (i32, i32), per_chunk: NonZeroUsize) -> std::ops::Range<usize> {
        self.queue_mut(queue).take(chunk, per_chunk)
    }

    pub(crate) fn end_due_ticks(&mut self) {
        self.ticks.end();
        self.random_ticks.end();
    }

    pub(crate) fn take_all_due_ticks(&mut self, per_chunk: NonZeroUsize) {
        self.ticks.take_all(per_chunk);
        self.random_ticks.take_all(per_chunk);
    }

    pub(crate) fn due_tick(&self, queue: TickQueue, index: usize) -> Option<crate::tick::ScheduledTick> {
        self.queue(queue).due_at(index)
    }

    pub(crate) fn unpruned_chunks(&self) -> &[(i32, i32)] {
        &self.unpruned
    }

    pub(crate) fn drop_generated_ticks(&mut self, dropped: &FxHashSet<(glam::IVec3, Option<i32>)>) {
        for position in self.unpruned.drain(..) {
            if self.chunks.contains_key(&position) {
                self.ticks.retain_in_chunk(position, |pos, block| !dropped.contains(&(pos, block)));
            }
        }
    }

    pub(crate) fn begin_ticks(&mut self) {
        self.tick_changes.clear();
    }

    pub(crate) fn begin_due_ticks(&mut self, random_speed: i32, random: &mut u64) {
        if self.ticks.now().is_multiple_of(crate::tick::SHUFFLE_INTERVAL) {
            self.area.reshuffle(random);
        }
        let gate = Gate {
            chunks: &self.chunks,
            area: &self.area,
        };
        self.ticks.begin(&gate);
        self.random_ticks.begin_by(&gate, random_speed.max(0) as u64);
    }

    pub(crate) fn commit_write(&mut self, write: &crate::block_tick::Write) -> Option<glam::IVec3> {
        let from = self.tick_changes.len();
        write.commit(&mut self.chunks, &mut self.ticks, &mut self.random_ticks, &mut self.tick_changes, &mut self.block_swaps);
        self.tick_changes[from..].iter().find(|change| change.notify).map(|change| change.pos)
    }

    pub(crate) fn commit_tick(&mut self, log: &WriteLog) {
        log.commit(&mut self.chunks, &mut self.ticks, &mut self.random_ticks, &mut self.tick_changes, &mut self.block_swaps);
    }

    pub(crate) fn install_block_entity_blocks(&mut self, blocks: &Arc<FxHashSet<i32>>) {
        if !Arc::ptr_eq(&self.block_swaps.blocks, blocks) {
            self.block_swaps.blocks = blocks.clone();
        }
    }

    pub(crate) fn has_block_swap(&self, pos: glam::IVec3) -> bool {
        self.block_swaps.swaps.iter().any(|swap| swap.pos == pos)
    }

    pub(crate) fn take_block_swaps(&mut self) -> Vec<BlockSwap> {
        std::mem::take(&mut self.block_swaps.swaps)
    }

    pub(crate) fn take_block_entities(&mut self, position: ChunkPos, taken: &[usize]) {
        if taken.is_empty() {
            return;
        }
        if let Some(chunk) = self.chunks.get_mut(&position) {
            Arc::make_mut(chunk).take_block_entities(taken);
        }
    }

    pub fn mark_chunk_dirty(&mut self, position: ChunkPos) {
        if self.storage.is_some()
            && let Some(chunk) = self.chunks.get_mut(&position)
            && !chunk.is_dirty()
        {
            Arc::make_mut(chunk).mark_dirty();
        }
    }

    pub(crate) fn finish_ticks(&mut self) -> &[TickChange] {
        self.persist_tick_changes();
        self.record_light_changes();
        &self.tick_changes
    }

    pub fn now(&self) -> u64 {
        self.ticks.now()
    }

    pub fn advance_ticks(&mut self, per_chunk: NonZeroUsize) {
        self.ticks.advance(
            &Gate {
                chunks: &self.chunks,
                area: &self.area,
            },
            per_chunk,
        );
        self.persist_tick_changes();
    }

    fn persist_scheduled(&mut self, pos: glam::IVec3) {
        self.persist_tick_changes();
        if self.storage.is_some()
            && let Some(chunk) = self.chunks.get_mut(&(pos.x >> 4, pos.z >> 4))
            && !chunk.is_dirty()
        {
            Arc::make_mut(chunk).mark_dirty();
        }
    }

    fn persist_tick_changes(&mut self) {
        let persistent = self.storage.is_some();
        let changed: Vec<ChunkPos> = self.ticks.take_changed().chain(self.random_ticks.take_changed()).collect();
        for position in changed {
            if let Some(chunk) = self.chunks.get_mut(&position)
                && persistent
                && chunk.is_stored()
                && !chunk.is_dirty()
            {
                Arc::make_mut(chunk).mark_dirty();
            }
        }
    }

    pub(crate) fn select_random_ticks(&self, (x, z): (i32, i32), speed: i32, budget: usize, random: &mut u64, out: &mut Vec<glam::IVec3>) {
        out.clear();
        let Some(chunk) = self.chunks.get(&(x, z)) else { return };
        let picks = speed.max(0) as usize;
        for (offset, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
            if sub_chunk.is_all_air() {
                continue;
            }
            let base_y = (chunk.min_sub_chunk_y() as i32 + offset as i32) * 16;
            for _ in 0..picks {
                if out.len() >= budget {
                    return;
                }
                let mut below = || chorus_block::tick::random_below(random, 16) as i32;
                let (dx, dy, dz) = (below(), below(), below());
                out.push(glam::IVec3::new(x * 16 + dx, base_y + dy, z * 16 + dz));
            }
        }
    }

    pub fn set_tick_area(&mut self, regions: &[TickRegion]) {
        self.area.set(regions);
    }

    pub fn tickable_chunks(&self, out: &mut Vec<(i32, i32)>) {
        self.area.order(self.chunks.keys().copied(), |(cx, cz)| chunk_is_tickable(&self.chunks, &self.area, cx, cz), out);
    }

    pub fn schedule_tick(&mut self, pos: glam::IVec3, delay: u64) {
        self.ticks.schedule(pos, delay);
        self.persist_tick_changes();
    }

    pub fn schedule_block_tick(&mut self, pos: glam::IVec3, block: BlockId, delay: u64, priority: i8) {
        self.ticks.schedule_block(pos, delay, priority, Some(block.raw()));
        self.persist_scheduled(pos);
    }

    pub fn schedule_tick_with_priority(&mut self, pos: glam::IVec3, delay: u64, priority: i8) {
        self.ticks.schedule_with_priority(pos, delay, priority);
        self.persist_scheduled(pos);
    }

    pub fn is_tick_scheduled(&self, pos: glam::IVec3) -> bool {
        self.ticks.is_scheduled(pos)
    }

    pub fn due_ticks(&self) -> impl Iterator<Item = crate::tick::ScheduledTick> + '_ {
        (0..self.ticks.due_len()).filter_map(|index| self.ticks.due_at(index))
    }

    pub fn pending_ticks_in(&self, x: i32, z: i32) -> Vec<PendingTick> {
        self.snapshot_ticks((x, z))
    }

    pub fn pending_ticks(&self) -> usize {
        self.ticks.len() + self.random_ticks.len()
    }

    pub fn has_pending_tick(&self, pos: glam::IVec3) -> bool {
        self.ticks.is_scheduled(pos) || self.random_ticks.is_scheduled(pos)
    }

    pub fn loaded_chunks(&self) -> impl Iterator<Item = ((i32, i32), &Chunk)> {
        self.chunks.iter().map(|(&position, chunk)| (position, &**chunk))
    }

    pub fn get_chunk(&self, x: i32, z: i32) -> Option<&Chunk> {
        self.chunks.get(&(x, z)).map(|chunk| &**chunk)
    }

    pub fn chunk_handle(&self, x: i32, z: i32) -> Option<Arc<Chunk>> {
        self.chunks.get(&(x, z)).cloned()
    }

    pub fn holds_chunk(&self, x: i32, z: i32, chunk: &Arc<Chunk>) -> bool {
        self.chunks.get(&(x, z)).is_some_and(|held| Arc::ptr_eq(held, chunk))
    }

    pub fn get_block(&self, pos: BlockPos, layer: usize) -> Option<BlockId> {
        let BlockPos { x, y, z } = pos;
        self.chunks
            .get(&(x >> 4, z >> 4))
            .and_then(|chunk| chunk.get_block((x & 0xF) as u8, y, (z & 0xF) as u8, layer))
            .map(BlockId)
    }

    pub fn insert_chunk(&mut self, x: i32, z: i32, chunk: Arc<Chunk>) {
        self.cancelled.remove(&(x, z));
        if self.chunks.insert((x, z), chunk).is_none() {
            self.available.push((x, z));
        }
        self.record(ChunkEvent::Loaded(x, z));
        if let Some(light) = &mut self.light {
            light.drop_chunk((x, z));
            light.queue_chunk((x, z));
        }
    }

    pub fn set_block(&mut self, pos: BlockPos, layer: usize, block_id: BlockId) -> bool {
        let BlockPos { x, y, z } = pos;
        let position = (x >> 4, z >> 4);
        let Some(chunk) = self.chunks.get_mut(&position) else { return false };
        let (local_x, local_z) = ((x & 0xF) as u8, (z & 0xF) as u8);
        let old = chunk.get_block(local_x, y, local_z, layer);
        let changed = Arc::make_mut(chunk).set_block(local_x, y, local_z, layer, block_id.0);
        if changed {
            self.block_swaps.record(pos.into(), layer, old, block_id.0);
            if let Some(light) = &mut self.light {
                light.block_changed(pos.into());
            }
        }
        changed
    }
}

fn attach_ticks(scheduled: &mut TickScheduler, random: &mut TickScheduler, ticks: Vec<PendingTick>) {
    for tick in ticks {
        match tick.queue {
            TickQueue::Scheduled => scheduled.attach([tick]),
            TickQueue::Random => random.attach([tick]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::error::PhaseError;
    use crate::generator::phase::{Phase, PhaseContext};
    use bevy_tasks::{AsyncComputeTaskPool, TaskPool};
    use glam::IVec2;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    static GENERATED: AtomicUsize = AtomicUsize::new(0);
    const WATCHED: i32 = 1000;

    struct Toy;

    impl Generator for Toy {
        type Terminal = ChunkPhase;
    }

    struct ChunkPhase;

    impl Phase<Toy> for ChunkPhase {
        type Output = Chunk;

        fn run(_: &Toy, cell: IVec2, _: &mut PhaseContext<Toy>) -> Result<Chunk, PhaseError> {
            if cell.x == WATCHED {
                GENERATED.fetch_add(1, Ordering::Relaxed);
            }
            Ok(Chunk::new(cell.x, cell.y, -4, 24, 0, 1))
        }
    }

    fn load(dimension: &mut Dimension, x: i32, z: i32) {
        dimension.request_chunk(x, z);
        let start = Instant::now();
        while dimension.get_chunk(x, z).is_none() {
            dimension.tick();
            assert!(start.elapsed() < Duration::from_secs(30), "the chunk never loaded");
        }
    }

    #[test]
    fn a_chunk_that_just_left_the_view_comes_back_without_generating_again() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut dimension = Dimension::new(DimensionType::Overworld, Toy);
        dimension.set_chunk_cache(1.0);
        dimension.set_focus(&[(WATCHED, 0)], 4, 50);
        load(&mut dimension, WATCHED, 0);
        dimension.take_available();
        let generated = GENERATED.load(Ordering::Relaxed);

        assert_eq!(dimension.unload_chunks(|_, _| false, &mut StoredBlockEntities::default()), 1);
        assert_eq!((dimension.chunk_count(), dimension.cached_count()), (0, 1));
        assert_eq!(dimension.take_unloaded(), vec![(WATCHED, 0)]);

        load(&mut dimension, WATCHED, 0);
        assert_eq!(GENERATED.load(Ordering::Relaxed), generated, "it came from the cache");
        assert_eq!(dimension.cached_count(), 0);
        assert_eq!(dimension.take_available(), vec![(WATCHED, 0)], "actors are loaded for it again");
    }

    #[test]
    fn a_cached_chunk_keeps_its_scheduled_ticks() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut dimension = Dimension::new(DimensionType::Overworld, Toy);
        dimension.set_chunk_cache(1.0);
        dimension.set_focus(&[(2000, 0)], 4, 50);
        load(&mut dimension, 2000, 0);
        let at = glam::IVec3::new(2000 * 16 + 3, 10, 5);
        dimension.schedule_tick(at, 7);

        assert_eq!(dimension.unload_chunks(|_, _| false, &mut StoredBlockEntities::default()), 1);
        assert!(dimension.ticks.snapshot_chunk((2000, 0)).is_empty());

        load(&mut dimension, 2000, 0);
        let ticks = dimension.ticks.snapshot_chunk((2000, 0));
        assert_eq!(ticks.iter().map(|tick| (tick.pos, tick.delay)).collect::<Vec<_>>(), vec![(at, 7)]);
    }

    #[test]
    fn the_cache_is_bounded_and_empties_when_nobody_is_in_view() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut dimension = Dimension::new(DimensionType::Overworld, Toy);
        dimension.set_chunk_cache(0.1);
        dimension.set_focus(&[(0, 0)], 10, 314);
        for x in 0..40 {
            load(&mut dimension, x, 0);
        }
        dimension.unload_chunks(|_, _| false, &mut StoredBlockEntities::default());
        assert_eq!(dimension.cached_count(), (0.1 * std::f64::consts::PI * 100.0) as usize);

        dimension.set_focus(&[], 10, 0);
        assert_eq!(dimension.cached_count(), 0);
    }
}
