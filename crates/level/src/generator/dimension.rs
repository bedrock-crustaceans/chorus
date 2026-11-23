use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use tracing::{error, warn};

use crate::chunk::{Chunk, PendingTick};
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use crate::fluid::{FluidRules, FluidTicks, Grid, Liquid};
use crate::generator::engine::{Engine, Immediate, LocateJob, Located};
use crate::generator::error::PhaseFailure;
use crate::generator::phase::Phase;
use crate::storage::{LevelStorage, StorageResult, spawn_io};
use chorus_core::config::ChunkSaving;
use crossbeam_channel::{Receiver, Sender};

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

    fn fluid_rules(&self) -> Option<FluidRules> {
        None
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

struct Fluids {
    rules: FluidRules,
    ticks: FluidTicks,
}

struct ChunkGrid<'a> {
    chunks: &'a mut HashMap<(i32, i32), Arc<Chunk>>,
    ticking: Option<&'a HashSet<(i32, i32)>>,
    changed: &'a mut Vec<(glam::IVec3, i32)>,
}

impl Grid for ChunkGrid<'_> {
    fn read(&self, pos: glam::IVec3) -> Option<i32> {
        self.chunks.get(&(pos.x >> 4, pos.z >> 4))?.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, 0)
    }

    fn write(&mut self, pos: glam::IVec3, block: i32) -> bool {
        let Some(chunk) = self.chunks.get_mut(&(pos.x >> 4, pos.z >> 4)) else { return false };
        if chunk.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, 0) == Some(block) {
            return false;
        }
        let changed = Arc::make_mut(chunk).set_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, 0, block);
        if changed {
            self.changed.push((pos, block));
        }
        changed
    }

    fn is_loaded(&self, pos: glam::IVec3) -> bool {
        self.chunks.contains_key(&(pos.x >> 4, pos.z >> 4))
    }

    fn can_tick(&self, pos: glam::IVec3) -> bool {
        if !self.chunks.contains_key(&(pos.x >> 4, pos.z >> 4)) {
            return false;
        }
        let (cx, cz) = (pos.x >> 4, pos.z >> 4);
        if self.ticking.is_some_and(|ticking| !ticking.contains(&(cx, cz))) {
            return false;
        }
        (-1..=1).all(|dx| (-1..=1).all(|dz| self.chunks.contains_key(&(cx + dx, cz + dz))))
    }
}

pub struct Dimension {
    pub dimension_type: DimensionType,
    definition: DimensionDefinition,
    world_id: i32,
    keep_loaded: bool,
    generator: Box<dyn WorldGenerator>,
    chunks: HashMap<(i32, i32), Arc<Chunk>>,
    fluids: Option<Fluids>,
    fluid_changes: Vec<(glam::IVec3, i32)>,
    ticking: Option<HashSet<(i32, i32)>>,
    storage: Option<Arc<LevelStorage>>,
    chunk_saving: ChunkSaving,
    persist: HashSet<(i32, i32)>,
    available: Vec<(i32, i32)>,
    unloaded: Vec<(i32, i32)>,
    block_tick_chunks: Vec<(i32, i32)>,
    current_tick: i64,
    loading: HashSet<(i32, i32)>,
    cancelled: HashSet<(i32, i32)>,
    loads: (Sender<LoadResult>, Receiver<LoadResult>),
    cold: HashMap<(i32, i32), Arc<Chunk>>,
    cold_order: VecDeque<(i32, i32)>,
    cold_capacity: usize,
    chunk_cache: f64,
    events: Vec<ChunkEvent>,
    events_base: u64,
    failed_saves: HashSet<(i32, i32)>,
}

type LoadResult = (i32, i32, StorageResult<Option<Chunk>>);

impl Dimension {
    pub fn new<G: Generator>(dimension_type: DimensionType, generator: G) -> Self {
        Self::with_definition(dimension_type, dimension_type.definition(), generator)
    }

    pub fn with_definition<G: Generator>(dimension_type: DimensionType, definition: DimensionDefinition, generator: G) -> Self {
        let fluids = generator.fluid_rules().map(|rules| Fluids { rules, ticks: FluidTicks::default() });
        Self {
            dimension_type,
            definition,
            world_id: dimension_type.id(),
            keep_loaded: false,
            generator: Box::new(Engine::new(generator)),
            chunks: HashMap::new(),
            fluids,
            fluid_changes: Vec::new(),
            ticking: None,
            storage: None,
            chunk_saving: ChunkSaving::default(),
            persist: HashSet::new(),
            available: Vec::new(),
            unloaded: Vec::new(),
            block_tick_chunks: Vec::new(),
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
        }
    }

    pub fn definition(&self) -> DimensionDefinition {
        self.definition
    }

    pub fn with_world_id(mut self, world_id: i32) -> Self {
        self.world_id = world_id;
        self
    }

    pub fn set_keep_loaded(&mut self, keep_loaded: bool) {
        self.keep_loaded = keep_loaded;
    }

    pub fn with_storage(mut self, storage: Arc<LevelStorage>) -> Self {
        self.storage = Some(storage);
        self
    }

    pub fn set_current_tick(&mut self, tick: i64) {
        self.current_tick = tick;
    }

    pub fn take_ticking_chunks(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.block_tick_chunks)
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

    pub fn set_pending_ticks(&mut self, x: i32, z: i32, ticks: Vec<PendingTick>) {
        if let Some(chunk) = self.chunks.get_mut(&(x, z)) {
            Arc::make_mut(chunk).set_pending_ticks(ticks);
        }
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

    fn keep_cold(&mut self, position: (i32, i32), chunk: Arc<Chunk>) {
        if self.cold.insert(position, chunk).is_none() {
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

    pub fn save(&mut self) -> usize {
        let dirty: Vec<(i32, i32)> = self.chunks.iter().filter(|(_, chunk)| chunk.is_dirty()).map(|(&position, _)| position).collect();
        let saved = dirty.into_iter().filter(|&position| self.save_chunk(position)).count();
        if let Some(storage) = &self.storage {
            storage.schedule_flush();
        }
        saved
    }

    fn snapshot_fluid_ticks(&mut self, position: (i32, i32)) {
        let (Some(fluids), Some(chunk)) = (&self.fluids, self.chunks.get_mut(&position)) else { return };
        let updates = fluids.ticks.peek_chunk(position);
        if updates.is_empty() && chunk.fluid_updates().is_empty() {
            return;
        }
        Arc::make_mut(chunk).set_fluid_updates(updates);
    }

    fn save_chunk(&mut self, position: (i32, i32)) -> bool {
        self.snapshot_fluid_ticks(position);
        let (Some(storage), Some(chunk)) = (&self.storage, self.chunks.get_mut(&position)) else {
            return false;
        };
        match storage.save_chunk(self.dimension_type, chunk, self.current_tick) {
            Ok(()) => {
                Arc::make_mut(chunk).mark_saved();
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

    pub fn id(&self) -> i32 {
        self.world_id
    }

    pub fn network_id(&self) -> i32 {
        self.dimension_type.id()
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
        if let Some(chunk) = self.cold.remove(&(x, z)) {
            self.cold_order.retain(|&position| position != (x, z));
            if self.loading.insert((x, z)) {
                let _ = self.loads.0.send((x, z, Ok(Some(Arc::unwrap_or_clone(chunk)))));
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
        let (storage, sender, dimension_type, definition, current_tick) = (storage.clone(), self.loads.0.clone(), self.dimension_type, self.definition, self.current_tick);
        spawn_io(move || {
            let _ = sender.send((x, z, storage.load_chunk(dimension_type, definition, x, z, current_tick)));
        });
    }

    pub fn request_chunks(&mut self, positions: &[(i32, i32)]) {
        for &(x, z) in positions {
            self.request_chunk(x, z);
        }
    }

    pub fn set_focus(&mut self, focus: &[(i32, i32)], radius: i32) {
        let view_chunks = std::f64::consts::PI * (radius as f64).powi(2);
        self.cold_capacity = (self.chunk_cache * view_chunks) as usize * focus.len();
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
                    if let Some(fluids) = &mut self.fluids {
                        for update in chunk.take_fluid_updates() {
                            fluids.ticks.add(update.pos, update.lava, update.delay);
                        }
                    }
                    if !chunk.pending_ticks().is_empty() && !self.chunks.contains_key(&(x, z)) {
                        self.block_tick_chunks.push((x, z));
                    }
                    if let std::collections::hash_map::Entry::Vacant(entry) = self.chunks.entry((x, z)) {
                        entry.insert(Arc::new(chunk));
                        self.record(ChunkEvent::Loaded(x, z));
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
                    if let Some(fluids) = &mut self.fluids {
                        for update in chunk.take_fluid_updates() {
                            fluids.ticks.add(update.pos, update.lava, update.delay);
                        }
                    }
                    chunk.mark_saved();
                    if self.persist.remove(&(x, z)) || self.chunk_saving == ChunkSaving::All {
                        chunk.mark_dirty();
                    }
                    self.chunks.insert((x, z), Arc::new(chunk));
                    self.record(ChunkEvent::Loaded(x, z));
                    generated.push((x, z));
                }
                Err(failure) => error!("failed to generate chunk ({x}, {z}) in {}: {failure}", self.name()),
            }
        }
        self.available.extend(generated.iter().copied());
        generated
    }

    pub fn unload_chunks(&mut self, keep: impl Fn(i32, i32) -> bool) -> usize {
        let mut candidates: HashSet<(i32, i32)> = self.chunks.keys().copied().collect();
        self.unload_candidates(&mut candidates, keep, usize::MAX).unloaded
    }

    pub fn unload_candidates(&mut self, candidates: &mut HashSet<(i32, i32)>, keep: impl Fn(i32, i32) -> bool, max_saves: usize) -> UnloadReport {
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
            self.snapshot_fluid_ticks(position);
            if self.chunks[&position].is_dirty() {
                if report.saved >= max_saves {
                    report.remaining += 1;
                    continue;
                }
                report.saved += 1;
                if !self.save_chunk(position) {
                    candidates.remove(&position);
                    continue;
                }
            }
            candidates.remove(&position);
            if let Some(chunk) = self.chunks.remove(&position) {
                self.keep_cold(position, chunk);
            }
            if let Some(fluids) = &mut self.fluids {
                fluids.ticks.drop_chunk(position);
            }
            self.failed_saves.remove(&position);
            self.unloaded.push(position);
            self.record(ChunkEvent::Unloaded(position.0, position.1));
            report.unloaded += 1;
        }
        if report.saved > 0
            && let Some(storage) = &self.storage
        {
            storage.schedule_flush();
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

    pub fn tick_fluids(&mut self) -> &[(glam::IVec3, i32)] {
        self.fluid_changes.clear();
        let Self {
            fluids,
            chunks,
            fluid_changes,
            ticking,
            ..
        } = self;
        if let Some(fluids) = fluids {
            let mut grid = ChunkGrid {
                chunks,
                ticking: ticking.as_ref(),
                changed: fluid_changes,
            };
            fluids.ticks.advance(&mut grid, &fluids.rules);
        }
        &self.fluid_changes
    }

    pub fn set_tick_area(&mut self, centres: &[(i32, i32)], distance: i32) {
        let distance = distance.max(0);
        let mut area = HashSet::with_capacity(centres.len() * ((2 * distance + 1) * (2 * distance + 1)) as usize);
        if distance > 0 {
            for &(cx, cz) in centres {
                for dx in -distance..=distance {
                    for dz in -distance..=distance {
                        area.insert((cx + dx, cz + dz));
                    }
                }
            }
        }
        self.ticking = Some(area);
    }

    pub fn has_fluid_rules(&self) -> bool {
        self.fluids.is_some()
    }

    pub fn set_fluid_rules(&mut self, rules: FluidRules) {
        match &mut self.fluids {
            Some(fluids) => fluids.rules = rules,
            None => self.fluids = Some(Fluids { rules, ticks: FluidTicks::default() }),
        }
    }

    pub fn liquid_at(&self, pos: glam::IVec3) -> Option<Liquid> {
        let block = self.get_block(pos.x, pos.y, pos.z, 0)?;
        self.fluids.as_ref()?.rules.liquid(block)
    }

    pub fn wake_fluid(&mut self, pos: glam::IVec3) {
        let Some(block) = self.get_block(pos.x, pos.y, pos.z, 0) else { return };
        let Some(fluids) = &mut self.fluids else { return };
        let Some(liquid) = fluids.rules.liquid(block) else { return };
        let delay = fluids.rules.motion(liquid.lava).delay;
        if !fluids.ticks.is_scheduled(pos, liquid.lava, delay) {
            fluids.ticks.add(pos, liquid.lava, delay);
        }
    }

    pub fn pending_fluid_ticks(&self) -> usize {
        self.fluids.as_ref().map_or(0, |fluids| fluids.ticks.len())
    }

    pub fn settle_fluids(&mut self, ticks: usize) {
        for _ in 0..=ticks {
            self.tick_fluids();
        }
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

    pub fn get_block(&self, x: i32, y: i32, z: i32, layer: usize) -> Option<i32> {
        self.chunks.get(&(x >> 4, z >> 4)).and_then(|chunk| chunk.get_block((x & 0xF) as u8, y, (z & 0xF) as u8, layer))
    }

    pub fn insert_chunk(&mut self, x: i32, z: i32, chunk: Arc<Chunk>) {
        self.cancelled.remove(&(x, z));
        if self.chunks.insert((x, z), chunk).is_none() {
            self.available.push((x, z));
        }
    }

    pub fn get_block_entity(&self, x: i32, y: i32, z: i32) -> Option<&nbtx::Value> {
        self.chunks.get(&(x >> 4, z >> 4))?.block_entity_at(x, y, z)
    }

    pub fn set_block_entity(&mut self, x: i32, y: i32, z: i32, data: nbtx::Value) -> bool {
        let Some(chunk) = self.chunks.get_mut(&(x >> 4, z >> 4)) else { return false };
        Arc::make_mut(chunk).set_block_entity(x, y, z, data);
        true
    }

    pub fn remove_block_entity(&mut self, x: i32, y: i32, z: i32) -> bool {
        let Some(chunk) = self.chunks.get_mut(&(x >> 4, z >> 4)) else { return false };
        Arc::make_mut(chunk).remove_block_entity(x, y, z)
    }

    pub fn set_block(&mut self, x: i32, y: i32, z: i32, layer: usize, block_id: i32) -> bool {
        let position = (x >> 4, z >> 4);
        let Some(chunk) = self.chunks.get_mut(&position) else { return false };
        Arc::make_mut(chunk).set_block((x & 0xF) as u8, y, (z & 0xF) as u8, layer, block_id)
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
        dimension.set_focus(&[(WATCHED, 0)], 4);
        load(&mut dimension, WATCHED, 0);
        dimension.take_available();
        let generated = GENERATED.load(Ordering::Relaxed);

        assert_eq!(dimension.unload_chunks(|_, _| false), 1);
        assert_eq!((dimension.chunk_count(), dimension.cached_count()), (0, 1));
        assert_eq!(dimension.take_unloaded(), vec![(WATCHED, 0)]);

        load(&mut dimension, WATCHED, 0);
        assert_eq!(GENERATED.load(Ordering::Relaxed), generated, "it came from the cache");
        assert_eq!(dimension.cached_count(), 0);
        assert_eq!(dimension.take_available(), vec![(WATCHED, 0)], "actors are loaded for it again");
    }

    #[test]
    fn the_cache_is_bounded_and_empties_when_nobody_is_in_view() {
        AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let mut dimension = Dimension::new(DimensionType::Overworld, Toy);
        dimension.set_chunk_cache(0.1);
        dimension.set_focus(&[(0, 0)], 10);
        for x in 0..40 {
            load(&mut dimension, x, 0);
        }
        dimension.unload_chunks(|_, _| false);
        assert_eq!(dimension.cached_count(), (0.1 * std::f64::consts::PI * 100.0) as usize);

        dimension.set_focus(&[], 10);
        assert_eq!(dimension.cached_count(), 0);
    }
}
