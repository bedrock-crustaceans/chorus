use crate::Tick;
use crate::block::block_id;
use crate::block::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::core::config::LevelConfig;
use crate::level::BlockUpdatedMessage;
use crate::level::chunk::{Chunk, PendingTick};
use crate::level::fluid::FluidRules;
use crate::level::generator::dimension::Dimension;
use crate::level::level::Level;
use crate::level::world_state::WorldState;
use crate::player::chunk_view::ChunkView;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Local, Query, Res, ResMut, Resource};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::IVec3;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use tracing::debug;

pub const MAX_SCHEDULED_TICKS_PER_TICK: usize = 256;
pub const MAX_NEIGHBOR_UPDATES_PER_TICK: usize = 1024;
pub const MAX_NEIGHBOR_DEPTH: u32 = 64;
pub const MAX_QUEUED_NEIGHBOR_UPDATES: usize = 16384;
pub const MAX_RANDOM_TICKS_PER_TICK: usize = 8192;
pub const GRAVITY_TICK_DELAY: i64 = 2;
const PRUNE_INTERVAL_TICKS: u32 = 20;

const GRASS_SPREAD_DOWN: i32 = 3;
const GRASS_SPREAD_UP: i32 = 1;

const NEIGHBOR_OFFSETS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

pub struct BlockContext<'a> {
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
    level: &'a Level,
    registry: &'a BlockRegistry,
    edits: Vec<(IVec3, i32)>,
    schedules: Vec<(IVec3, i32, i64)>,
    random_state: u64,
}

pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[derive(Resource, Clone, Debug)]
pub struct RandomTickRng {
    state: u64,
}

impl RandomTickRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        splitmix64(&mut self.state)
    }

    pub fn below(&mut self, bound: u32) -> u32 {
        (((self.next_u64() >> 32) * bound as u64) >> 32) as u32
    }
}

impl Default for RandomTickRng {
    fn default() -> Self {
        Self::new(rand::random())
    }
}

impl<'a> BlockContext<'a> {
    pub fn new(level: &'a Level, registry: &'a BlockRegistry, dimension: i32, position: IVec3, block_id: i32) -> Self {
        Self {
            dimension,
            position,
            block_id,
            level,
            registry,
            edits: Vec::new(),
            schedules: Vec::new(),
            random_state: 0,
        }
    }

    pub fn with_random_state(mut self, state: u64) -> Self {
        self.random_state = state;
        self
    }

    pub fn random_below(&mut self, bound: u32) -> u32 {
        (((splitmix64(&mut self.random_state) >> 32) * bound as u64) >> 32) as u32
    }

    pub fn registry(&self) -> &'a BlockRegistry {
        self.registry
    }

    pub fn mechanic_at(&self, position: IVec3) -> Option<BlockMechanic> {
        let block = self.block_at(position)?;
        self.registry.component::<BlockMechanicComponent>(block).map(|component| component.mechanic)
    }

    pub fn block_id_of(&self, identifier: &str) -> Option<i32> {
        self.registry.get_block_id(identifier)
    }

    pub fn identifier_at(&self, position: IVec3) -> Option<&'a str> {
        self.registry.get_permutation(self.block_at(position)?).map(|permutation| permutation.get_identifier())
    }

    pub fn identifier(&self) -> Option<&'a str> {
        self.registry.get_permutation(self.block_id).map(|permutation| permutation.get_identifier())
    }

    pub fn air_id(&self) -> i32 {
        self.registry.get_block_id(block_id::AIR).unwrap_or(0)
    }

    pub fn block_at(&self, position: IVec3) -> Option<i32> {
        self.level.get_block(self.dimension, position.x, position.y, position.z, 0)
    }

    pub fn is_air_at(&self, position: IVec3) -> bool {
        self.block_at(position) == Some(self.air_id())
    }

    pub fn set_block(&mut self, position: IVec3, block_id: i32) {
        self.edits.push((position, block_id));
    }

    pub fn schedule(&mut self, delay: i64) {
        self.schedule_at(self.position, delay);
    }

    pub fn schedule_at(&mut self, position: IVec3, delay: i64) {
        if let Some(block_id) = self.block_at(position) {
            self.schedules.push((position, block_id, delay));
        }
    }
}

pub type BlockHandler = fn(&mut BlockContext);

#[derive(Clone, Copy, Default)]
pub struct BlockBehavior {
    pub on_neighbor_change: Option<BlockHandler>,
    pub on_scheduled_tick: Option<BlockHandler>,
    pub on_random_tick: Option<BlockHandler>,
}

impl BlockBehavior {
    pub fn on_neighbor_change(mut self, handler: BlockHandler) -> Self {
        self.on_neighbor_change = Some(handler);
        self
    }

    pub fn on_scheduled_tick(mut self, handler: BlockHandler) -> Self {
        self.on_scheduled_tick = Some(handler);
        self
    }

    pub fn on_random_tick(mut self, handler: BlockHandler) -> Self {
        self.on_random_tick = Some(handler);
        self
    }
}

#[derive(Resource, Default)]
pub struct BlockBehaviors {
    by_block: HashMap<i32, BlockBehavior>,
    exact: HashMap<String, BlockBehavior>,
    suffixes: Vec<(String, BlockBehavior)>,
}

impl BlockBehaviors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn vanilla(registry: &BlockRegistry) -> Self {
        let mut behaviors = Self::new();
        for permutation in registry.permutations() {
            let block = permutation.get_hash();
            if let Some(component) = registry.component::<BlockMechanicComponent>(block) {
                behaviors.by_block.insert(block, mechanic_behavior(component.mechanic));
            }
        }
        behaviors
    }

    pub fn register(&mut self, identifier: impl Into<String>, behavior: BlockBehavior) {
        self.exact.insert(identifier.into(), behavior);
    }

    pub fn register_suffix(&mut self, suffix: impl Into<String>, behavior: BlockBehavior) {
        self.suffixes.push((suffix.into(), behavior));
    }

    pub fn resolve(&self, identifier: &str) -> Option<BlockBehavior> {
        self.exact
            .get(identifier)
            .or_else(|| self.suffixes.iter().find(|(suffix, _)| identifier.ends_with(suffix.as_str())).map(|(_, behavior)| behavior))
            .copied()
    }

    pub fn for_block(&self, registry: &BlockRegistry, block_id: i32) -> Option<BlockBehavior> {
        if let Some(behavior) = self.by_block.get(&block_id) {
            return Some(*behavior);
        }
        if self.exact.is_empty() && self.suffixes.is_empty() {
            return None;
        }
        self.resolve(registry.get_permutation(block_id)?.get_identifier())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScheduledTick {
    pub target: i64,
    pub sequence: u64,
    pub position: [i32; 3],
    pub block_id: i32,
}

type ChunkKey = (i32, i32);
type TickKey = ([i32; 3], i32);

#[derive(Default)]
pub struct ScheduledTicks {
    heap: BinaryHeap<Reverse<ScheduledTick>>,
    by_chunk: HashMap<ChunkKey, HashMap<TickKey, (i64, u64)>>,
    count: usize,
    dirty_chunks: HashSet<ChunkKey>,
    sequence: u64,
}

fn chunk_of(position: [i32; 3]) -> ChunkKey {
    (position[0] >> 4, position[2] >> 4)
}

impl ScheduledTicks {
    pub fn schedule(&mut self, position: IVec3, block_id: i32, target: i64) -> bool {
        let position = position.to_array();
        let chunk = chunk_of(position);
        let entries = self.by_chunk.entry(chunk).or_default();
        if entries.contains_key(&(position, block_id)) {
            return false;
        }
        self.sequence += 1;
        entries.insert((position, block_id), (target, self.sequence));
        self.count += 1;
        self.dirty_chunks.insert(chunk);
        self.heap.push(Reverse(ScheduledTick {
            target,
            sequence: self.sequence,
            position,
            block_id,
        }));
        true
    }

    pub fn pop_due(&mut self, now: i64) -> Option<ScheduledTick> {
        loop {
            if self.heap.peek()?.0.target > now {
                return None;
            }
            let Reverse(tick) = self.heap.pop()?;
            let chunk = chunk_of(tick.position);
            let Some(entries) = self.by_chunk.get_mut(&chunk) else {
                continue;
            };
            let key = (tick.position, tick.block_id);
            if entries.get(&key).is_none_or(|&(_, sequence)| sequence != tick.sequence) {
                continue;
            }
            entries.remove(&key);
            if entries.is_empty() {
                self.by_chunk.remove(&chunk);
            }
            self.count -= 1;
            self.dirty_chunks.insert(chunk);
            return Some(tick);
        }
    }

    pub fn take_dirty_chunks(&mut self) -> Vec<ChunkKey> {
        self.dirty_chunks.drain().collect()
    }

    pub fn chunks_with_ticks(&self) -> Vec<ChunkKey> {
        self.by_chunk.keys().copied().collect()
    }

    pub fn remove_chunk(&mut self, chunk: ChunkKey) -> usize {
        let removed = self.by_chunk.remove(&chunk).map_or(0, |entries| entries.len());
        self.count -= removed;
        self.dirty_chunks.remove(&chunk);
        if self.heap.len() > self.count * 2 + 1024 {
            self.compact_heap();
        }
        removed
    }

    fn compact_heap(&mut self) {
        let by_chunk = &self.by_chunk;
        self.heap.retain(|Reverse(tick)| {
            by_chunk
                .get(&chunk_of(tick.position))
                .and_then(|entries| entries.get(&(tick.position, tick.block_id)))
                .is_some_and(|&(_, sequence)| sequence == tick.sequence)
        });
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn entries_in_chunk(&self, chunk: ChunkKey) -> Vec<ScheduledTick> {
        let mut entries: Vec<ScheduledTick> = self
            .by_chunk
            .get(&chunk)
            .into_iter()
            .flatten()
            .map(|(&(position, block_id), &(target, sequence))| ScheduledTick { target, sequence, position, block_id })
            .collect();
        entries.sort_unstable();
        entries
    }

    pub fn entries(&self) -> Vec<ScheduledTick> {
        let mut entries: Vec<ScheduledTick> = self.by_chunk.keys().flat_map(|&chunk| self.entries_in_chunk(chunk)).collect();
        entries.sort_unstable();
        entries
    }
}

#[derive(Resource, Default)]
pub struct BlockTicks {
    dimensions: HashMap<i32, ScheduledTicks>,
}

impl BlockTicks {
    pub fn schedule(&mut self, dimension: i32, position: IVec3, block_id: i32, target: i64) -> bool {
        self.dimensions.entry(dimension).or_default().schedule(position, block_id, target)
    }

    pub fn dimension(&self, dimension: i32) -> Option<&ScheduledTicks> {
        self.dimensions.get(&dimension)
    }

    pub fn dimension_mut(&mut self, dimension: i32) -> &mut ScheduledTicks {
        self.dimensions.entry(dimension).or_default()
    }

    pub fn len(&self) -> usize {
        self.dimensions.values().map(ScheduledTicks::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.dimensions.values().all(ScheduledTicks::is_empty)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborUpdate {
    pub dimension: i32,
    pub position: IVec3,
    pub depth: u32,
}

#[derive(Resource, Default)]
pub struct BlockUpdates {
    queue: VecDeque<NeighborUpdate>,
}

impl BlockUpdates {
    pub fn notify(&mut self, dimension: i32, position: IVec3) {
        self.enqueue(dimension, position, 0);
    }

    fn enqueue(&mut self, dimension: i32, position: IVec3, depth: u32) {
        if depth > MAX_NEIGHBOR_DEPTH {
            debug!("dropping neighbor updates at {position} in dimension {dimension}: chain deeper than {MAX_NEIGHBOR_DEPTH}");
            return;
        }
        for target in std::iter::once(position).chain(NEIGHBOR_OFFSETS.iter().map(|offset| position + offset)) {
            if self.queue.len() >= MAX_QUEUED_NEIGHBOR_UPDATES {
                debug!("dropping neighbor updates at {position} in dimension {dimension}: queue full");
                return;
            }
            self.queue.push_back(NeighborUpdate { dimension, position: target, depth });
        }
    }

    pub fn pop(&mut self) -> Option<NeighborUpdate> {
        self.queue.pop_front()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[derive(Clone, Copy)]
enum Trigger {
    NeighborChange,
    ScheduledTick,
    RandomTick,
}

struct Runner<'a> {
    level: &'a mut Level,
    registry: &'a BlockRegistry,
    behaviors: &'a BlockBehaviors,
    ticks: &'a mut BlockTicks,
    updates: &'a mut BlockUpdates,
    now: i64,
    rng: &'a mut RandomTickRng,
    changes: Vec<BlockUpdatedMessage>,
}

impl Runner<'_> {
    fn run(mut self) -> Vec<BlockUpdatedMessage> {
        let mut processed = 0;
        let mut dimensions: Vec<i32> = self.ticks.dimensions.keys().copied().collect();
        dimensions.sort_unstable();
        for dimension in dimensions {
            while processed < MAX_SCHEDULED_TICKS_PER_TICK {
                let Some(tick) = self.ticks.dimension_mut(dimension).pop_due(self.now) else {
                    break;
                };
                processed += 1;
                self.dispatch(dimension, IVec3::from_array(tick.position), 0, Trigger::ScheduledTick, Some(tick.block_id));
            }
        }

        for _ in 0..MAX_NEIGHBOR_UPDATES_PER_TICK {
            let Some(update) = self.updates.pop() else {
                break;
            };
            self.dispatch(update.dimension, update.position, update.depth, Trigger::NeighborChange, None);
        }
        self.changes
    }

    fn dispatch(&mut self, dimension: i32, position: IVec3, depth: u32, trigger: Trigger, expected: Option<i32>) {
        let Some(block_id) = self.level.get_block(dimension, position.x, position.y, position.z, 0) else {
            return;
        };
        if expected.is_some_and(|expected| expected != block_id) {
            return;
        }
        if matches!(trigger, Trigger::NeighborChange)
            && let Some(dim) = self.level.dimension_mut(dimension)
        {
            dim.wake_fluid(position);
        }
        let Some(behavior) = self.behaviors.for_block(self.registry, block_id) else {
            return;
        };
        let handler = match trigger {
            Trigger::NeighborChange => behavior.on_neighbor_change,
            Trigger::ScheduledTick => behavior.on_scheduled_tick,
            Trigger::RandomTick => behavior.on_random_tick,
        };
        let Some(handler) = handler else {
            return;
        };

        let mut context = BlockContext::new(self.level, self.registry, dimension, position, block_id).with_random_state(self.rng.next_u64());
        handler(&mut context);
        let BlockContext { edits, schedules, .. } = context;
        for (target, block_id, delay) in schedules {
            self.ticks.schedule(dimension, target, block_id, self.now + delay);
        }
        for (target, block_id) in edits {
            let changed = self.level.dimension_mut(dimension).is_some_and(|dim| dim.set_block(target.x, target.y, target.z, 0, block_id));
            if changed {
                self.changes.push(BlockUpdatedMessage {
                    dimension_id: dimension,
                    x: target.x,
                    y: target.y,
                    z: target.z,
                    layer: 0,
                    block_id,
                });
                self.updates.enqueue(dimension, target, depth + 1);
            }
        }
    }
}

pub fn install_fluid_rules(level: &mut Level, registry: &BlockRegistry) {
    for dimension in level.dimensions_mut() {
        if dimension.has_fluid_rules() {
            continue;
        }
        if let Some(rules) = FluidRules::from_registry(registry) {
            dimension.set_fluid_rules(rules);
        }
    }
}

pub fn wake_drained_fluids(mut reader: MessageReader<BlockUpdatedMessage>, mut level: ResMut<Level>) {
    if reader.is_empty() {
        return;
    }
    for message in reader.read() {
        let Some(dimension) = level.dimension_mut(message.dimension_id) else { continue };
        wake_fluids_around_drain(dimension, IVec3::new(message.x, message.y, message.z));
    }
}

fn wake_fluids_around_drain(dimension: &mut Dimension, position: IVec3) {
    if dimension.liquid_at(position).is_some() {
        return;
    }
    for offset in NEIGHBOR_OFFSETS {
        dimension.wake_fluid(position + offset);
    }
}

pub fn process_block_behaviors(level: &mut Level, registry: &BlockRegistry, behaviors: &BlockBehaviors, ticks: &mut BlockTicks, updates: &mut BlockUpdates, now: i64) -> Vec<BlockUpdatedMessage> {
    install_fluid_rules(level, registry);
    Runner {
        level,
        registry,
        behaviors,
        ticks,
        updates,
        now,
        rng: &mut RandomTickRng::new(now as u64),
        changes: Vec::new(),
    }
    .run()
}

pub fn random_tick_positions(rng: &mut RandomTickRng, chunk: &Chunk, speed: i32, budget: usize) -> Vec<IVec3> {
    let mut positions = Vec::new();
    let picks = speed.max(0) as usize;
    for (offset, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
        if sub_chunk.is_all_air() {
            continue;
        }
        let base_y = (chunk.min_sub_chunk_y() as i32 + offset as i32) * 16;
        for _ in 0..picks {
            if positions.len() >= budget {
                return positions;
            }
            let (x, y, z) = (rng.below(16) as i32, rng.below(16) as i32, rng.below(16) as i32);
            positions.push(IVec3::new(chunk.x * 16 + x, base_y + y, chunk.z * 16 + z));
        }
    }
    positions
}

pub fn simulated_chunks(views: impl IntoIterator<Item = (i32, (i32, i32))>, distance: i32) -> Vec<(i32, (i32, i32))> {
    let mut chunks = HashSet::new();
    for (dimension, (center_x, center_z)) in views {
        for dx in -distance..=distance {
            for dz in -distance..=distance {
                if dx * dx + dz * dz <= distance * distance {
                    chunks.insert((dimension, (center_x + dx, center_z + dz)));
                }
            }
        }
    }
    let mut chunks: Vec<_> = chunks.into_iter().collect();
    chunks.sort_unstable();
    chunks
}

#[derive(Clone, Copy)]
pub struct RandomTickPlan<'a> {
    pub chunks: &'a [(i32, (i32, i32))],
    pub speed: i32,
    pub now: i64,
}

pub fn process_random_ticks(
    level: &mut Level,
    registry: &BlockRegistry,
    behaviors: &BlockBehaviors,
    ticks: &mut BlockTicks,
    updates: &mut BlockUpdates,
    rng: &mut RandomTickRng,
    plan: &RandomTickPlan,
) -> Vec<BlockUpdatedMessage> {
    let RandomTickPlan { chunks, speed, now } = *plan;
    let mut targets = Vec::new();
    for &(dimension, (x, z)) in chunks {
        let Some(chunk) = level.dimension(dimension).and_then(|dimension| dimension.get_chunk(x, z)) else {
            continue;
        };
        let budget = MAX_RANDOM_TICKS_PER_TICK - targets.len();
        targets.extend(random_tick_positions(rng, chunk, speed, budget).into_iter().map(|position| (dimension, position)));
        if targets.len() >= MAX_RANDOM_TICKS_PER_TICK {
            break;
        }
    }
    let mut runner = Runner {
        level,
        registry,
        behaviors,
        ticks,
        updates,
        now,
        rng,
        changes: Vec::new(),
    };
    for (dimension, position) in targets {
        runner.dispatch(dimension, position, 0, Trigger::RandomTick, None);
    }
    runner.changes
}

pub fn load_pending_ticks(level: &mut Level, ticks: &mut BlockTicks) {
    for dimension in level.dimensions_mut() {
        let id = dimension.id();
        for (x, z) in dimension.take_ticking_chunks() {
            let Some(chunk) = dimension.get_chunk(x, z) else {
                continue;
            };
            for tick in chunk.pending_ticks() {
                ticks.schedule(id, IVec3::from_array(tick.position), tick.block_id, tick.time);
            }
        }
    }
}

pub fn sync_pending_ticks(level: &mut Level, ticks: &mut BlockTicks) {
    for (&id, scheduled) in ticks.dimensions.iter_mut() {
        let dirty = scheduled.take_dirty_chunks();
        if dirty.is_empty() {
            continue;
        }
        let Some(dimension) = level.dimension_mut(id) else {
            continue;
        };
        for chunk in dirty {
            let list = scheduled
                .entries_in_chunk(chunk)
                .into_iter()
                .map(|tick| PendingTick {
                    position: tick.position,
                    block_id: tick.block_id,
                    time: tick.target,
                })
                .collect();
            dimension.set_pending_ticks(chunk.0, chunk.1, list);
        }
    }
}

pub fn prune_unloaded_ticks(level: &Level, ticks: &mut BlockTicks) {
    for (&id, scheduled) in ticks.dimensions.iter_mut() {
        let dimension = level.dimension(id);
        for chunk in scheduled.chunks_with_ticks() {
            if dimension.is_none_or(|dimension| dimension.get_chunk(chunk.0, chunk.1).is_none()) {
                scheduled.remove_chunk(chunk);
            }
        }
    }
}

#[derive(SystemParam)]
pub struct BlockMechanics<'w> {
    registry: Res<'w, BlockRegistry>,
    behaviors: Res<'w, BlockBehaviors>,
    ticks: ResMut<'w, BlockTicks>,
    updates: ResMut<'w, BlockUpdates>,
}

pub fn run_random_ticks(
    config: Res<LevelConfig>,
    views: Query<&ChunkView>,
    mut level: ResMut<Level>,
    mechanics: BlockMechanics,
    mut rng: ResMut<RandomTickRng>,
    world_state: Res<WorldState>,
    mut writer: MessageWriter<BlockUpdatedMessage>,
) {
    let speed = world_state.rules.random_tick_speed;
    if speed <= 0 {
        return;
    }
    let distance = config.tick_distance.min(config.max_view_distance).max(0);
    let chunks = simulated_chunks(views.iter().filter_map(|view| Some((view.dimension, view.center?))), distance);
    let plan = RandomTickPlan {
        chunks: &chunks,
        speed,
        now: world_state.world_ticks,
    };
    let BlockMechanics {
        registry,
        behaviors,
        mut ticks,
        mut updates,
    } = mechanics;
    let changes = process_random_ticks(&mut level, &registry, &behaviors, &mut ticks, &mut updates, &mut rng, &plan);
    writer.write_batch(changes);
}

pub fn run_block_behaviors(mut level: ResMut<Level>, mechanics: BlockMechanics, world_state: Res<WorldState>, mut prune_countdown: Local<u32>, mut writer: MessageWriter<BlockUpdatedMessage>) {
    let BlockMechanics {
        registry,
        behaviors,
        mut ticks,
        mut updates,
    } = mechanics;
    load_pending_ticks(&mut level, &mut ticks);
    let changes = process_block_behaviors(&mut level, &registry, &behaviors, &mut ticks, &mut updates, world_state.world_ticks);
    writer.write_batch(changes);
    sync_pending_ticks(&mut level, &mut ticks);
    *prune_countdown += 1;
    if *prune_countdown >= PRUNE_INTERVAL_TICKS {
        *prune_countdown = 0;
        prune_unloaded_ticks(&level, &mut ticks);
    }
}

fn gravity_neighbor_change(context: &mut BlockContext) {
    if context.is_air_at(context.position + IVec3::NEG_Y) {
        context.schedule(GRAVITY_TICK_DELAY);
    }
}

fn gravity_scheduled_tick(context: &mut BlockContext) {
    let mut landing = context.position + IVec3::NEG_Y;
    if !context.is_air_at(landing) {
        return;
    }
    while context.is_air_at(landing + IVec3::NEG_Y) {
        landing += IVec3::NEG_Y;
    }
    context.set_block(context.position, context.air_id());
    context.set_block(landing, context.block_id);
}

fn lets_light_through(identifier: &str, plant: bool) -> bool {
    plant
        || identifier == block_id::AIR
        || identifier == block_id::WATER
        || identifier == block_id::FLOWING_WATER
        || identifier == block_id::SNOW_LAYER
        || identifier.ends_with("_leaves")
        || identifier.contains("glass")
}

fn mechanic_behavior(mechanic: BlockMechanic) -> BlockBehavior {
    match mechanic {
        BlockMechanic::Falling => BlockBehavior::default().on_neighbor_change(gravity_neighbor_change).on_scheduled_tick(gravity_scheduled_tick),
        BlockMechanic::SupportedPlant => BlockBehavior::default().on_neighbor_change(plant_neighbor_change),
        BlockMechanic::GrassSpread { .. } => BlockBehavior::default().on_random_tick(grass_random_tick),
        BlockMechanic::Bed => crate::world::bed::bed_behavior(),
    }
}

fn grass_random_tick(context: &mut BlockContext) {
    let Some(BlockMechanic::GrassSpread { bare }) = context.mechanic_at(context.position) else {
        return;
    };
    let above = context.position + IVec3::Y;
    let Some(covering) = context.identifier_at(above) else {
        return;
    };
    let Some(dirt) = context.block_id_of(bare) else {
        return;
    };
    let grass = context.block_id;
    let covered_by_plant = context.mechanic_at(above) == Some(BlockMechanic::SupportedPlant);
    if !lets_light_through(covering, covered_by_plant) {
        context.set_block(context.position, dirt);
        return;
    }
    let offset = IVec3::new(
        context.random_below(3) as i32 - 1,
        context.random_below((GRASS_SPREAD_DOWN + GRASS_SPREAD_UP + 1) as u32) as i32 - GRASS_SPREAD_DOWN,
        context.random_below(3) as i32 - 1,
    );
    let target = context.position + offset;
    if context.block_at(target) == Some(dirt) && context.is_air_at(target + IVec3::Y) {
        context.set_block(target, grass);
    }
}

fn plant_neighbor_change(context: &mut BlockContext) {
    if context.is_air_at(context.position + IVec3::NEG_Y) {
        context.set_block(context.position, context.air_id());
    }
}

fn init_behaviors(registry: Res<BlockRegistry>, mut commands: Commands) {
    commands.insert_resource(BlockBehaviors::vanilla(&registry));
}

pub struct BlockBehaviorPlugin;

impl Plugin for BlockBehaviorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockTicks>()
            .init_resource::<BlockUpdates>()
            .init_resource::<RandomTickRng>()
            .add_systems(bevy_app::Startup, init_behaviors.after(BlockRegistry::init))
            .add_systems(
                Tick,
                (run_random_ticks, run_block_behaviors).chain().in_set(GameSet::World).after(crate::world::block::handle_block_actions),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::level::fluid::Liquid;
    use crate::level::generator::dimension::ChunkEvent;
    use crate::level::generator::r#impl::flat::{FlatGenerator, FlatLayer};
    use crate::world::block::tests::flat_level;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture {
        level: Level,
        blocks: BlockRegistry,
        behaviors: BlockBehaviors,
        ticks: BlockTicks,
        updates: BlockUpdates,
    }

    impl Fixture {
        fn new() -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
            let level = flat_level(&blocks);
            let behaviors = BlockBehaviors::vanilla(&blocks);
            Self {
                level,
                blocks,
                behaviors,
                ticks: BlockTicks::default(),
                updates: BlockUpdates::default(),
            }
        }

        fn id(&self, identifier: &str) -> i32 {
            self.blocks.get_block_id(identifier).expect(identifier)
        }

        fn at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
            self.level.get_block(0, x, y, z, 0)
        }

        fn place(&mut self, position: IVec3, identifier: &str) {
            let id = self.id(identifier);
            assert!(self.level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, id));
            self.updates.notify(0, position);
        }

        fn step(&mut self, now: i64) -> Vec<BlockUpdatedMessage> {
            process_block_behaviors(&mut self.level, &self.blocks, &self.behaviors, &mut self.ticks, &mut self.updates, now)
        }
    }

    fn tower_handler(context: &mut BlockContext) {
        context.set_block(context.position + IVec3::Y, context.block_id);
    }

    #[test]
    fn sand_over_air_falls_after_the_delay() {
        let mut fixture = Fixture::new();
        let sand = fixture.id("minecraft:sand");
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");

        fixture.step(1);
        assert_eq!(fixture.at(0, 10, 0), Some(sand), "waits for the scheduled tick");
        assert_eq!(fixture.ticks.len(), 1);

        fixture.step(2);
        assert_eq!(fixture.at(0, 10, 0), Some(sand));

        let changes = fixture.step(1 + GRAVITY_TICK_DELAY);
        assert_eq!(fixture.at(0, 10, 0), Some(air));
        assert_eq!(fixture.at(0, 4, 0), Some(sand), "lands on the stone surface");
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn stacked_gravity_blocks_fall_together() {
        let mut fixture = Fixture::new();
        let gravel = fixture.id("minecraft:gravel");
        let powder = fixture.id("minecraft:white_concrete_powder");
        fixture.place(IVec3::new(0, 9, 0), "minecraft:gravel");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:white_concrete_powder");

        for now in 1..=12 {
            fixture.step(now);
        }
        assert_eq!(fixture.at(0, 4, 0), Some(gravel));
        assert_eq!(fixture.at(0, 5, 0), Some(powder));
        assert_eq!(fixture.at(0, 9, 0), fixture.at(0, 10, 0));
        assert!(fixture.ticks.is_empty());
    }

    #[test]
    fn supported_gravity_block_stays() {
        let mut fixture = Fixture::new();
        let sand = fixture.id("minecraft:sand");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:sand");
        for now in 1..=5 {
            fixture.step(now);
        }
        assert_eq!(fixture.at(0, 4, 0), Some(sand));
        assert!(fixture.ticks.is_empty());
    }

    #[test]
    fn flower_breaks_when_support_is_removed() {
        let mut fixture = Fixture::new();
        let poppy = fixture.id("minecraft:poppy");
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:poppy");
        fixture.step(1);
        assert_eq!(fixture.at(0, 4, 0), Some(poppy), "supported flower stays");

        fixture.place(IVec3::new(0, 3, 0), "minecraft:air");
        fixture.step(2);
        assert_eq!(fixture.at(0, 4, 0), Some(air));
    }

    #[test]
    fn scheduled_ticks_run_in_target_then_insertion_order() {
        let mut ticks = ScheduledTicks::default();
        assert!(ticks.schedule(IVec3::new(1, 0, 0), 7, 5));
        assert!(ticks.schedule(IVec3::new(2, 0, 0), 7, 3));
        assert!(ticks.schedule(IVec3::new(3, 0, 0), 7, 5));
        assert!(ticks.schedule(IVec3::new(4, 0, 0), 7, 3));
        assert_eq!(ticks.entries().len(), 4);

        assert!(ticks.pop_due(2).is_none());
        let order: Vec<i32> = std::iter::from_fn(|| ticks.pop_due(5)).map(|tick| tick.position[0]).collect();
        assert_eq!(order, vec![2, 4, 1, 3]);
        assert!(ticks.is_empty());
    }

    #[test]
    fn scheduled_ticks_dedupe_per_position_and_block() {
        let mut ticks = ScheduledTicks::default();
        assert!(ticks.schedule(IVec3::ZERO, 1, 4));
        assert!(!ticks.schedule(IVec3::ZERO, 1, 9));
        assert!(ticks.schedule(IVec3::ZERO, 2, 4));
        assert!(ticks.schedule(IVec3::X, 1, 4));
        assert_eq!(ticks.len(), 3);

        assert_eq!(ticks.pop_due(4).unwrap().target, 4);
        assert!(ticks.schedule(IVec3::ZERO, 1, 6));
    }

    #[test]
    fn scheduled_tick_budget_defers_the_rest() {
        let mut fixture = Fixture::new();
        let glass = fixture.id("minecraft:glass");
        fixture.behaviors.register("minecraft:glass", BlockBehavior::default().on_scheduled_tick(|_| {}));
        let total = MAX_SCHEDULED_TICKS_PER_TICK + 10;
        for index in 0..total {
            let position = IVec3::new((index % 16) as i32, 10 + (index / 16) as i32, 0);
            assert!(fixture.level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, glass));
            fixture.ticks.schedule(0, position, glass, 1);
        }

        fixture.step(1);
        assert_eq!(fixture.ticks.len(), 10);
        fixture.step(2);
        assert!(fixture.ticks.is_empty());
    }

    #[test]
    fn stale_scheduled_tick_is_ignored() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");
        fixture.step(1);
        fixture.level.dimension_mut(0).unwrap().set_block(0, 10, 0, 0, air);
        fixture.step(1 + GRAVITY_TICK_DELAY);
        assert_eq!(fixture.at(0, 4, 0), Some(air));
    }

    #[test]
    fn neighbor_chains_stop_at_the_depth_limit() {
        let mut fixture = Fixture::new();
        let glass = fixture.id("minecraft:glass");
        let air = fixture.id("minecraft:air");
        fixture.behaviors.register("minecraft:glass", BlockBehavior::default().on_neighbor_change(tower_handler));
        let origin = IVec3::new(0, 4, 0);
        fixture.place(origin, "minecraft:glass");

        fixture.step(1);

        let top = origin.y + 2 * (MAX_NEIGHBOR_DEPTH as i32 + 1);
        assert_eq!(fixture.at(0, top, 0), Some(glass), "the self and above entries of the last allowed depth still place");
        assert_eq!(fixture.at(0, top + 1, 0), Some(air), "deeper updates are dropped");
    }

    #[test]
    fn neighbor_update_budget_leaves_the_rest_queued() {
        let mut fixture = Fixture::new();
        for index in 0..(MAX_NEIGHBOR_UPDATES_PER_TICK / 7 + 5) {
            fixture.updates.notify(0, IVec3::new(0, 20 + index as i32, 0));
        }
        let queued = fixture.updates.len();
        fixture.step(1);
        assert_eq!(fixture.updates.len(), queued - MAX_NEIGHBOR_UPDATES_PER_TICK);
    }

    static COUNTED: AtomicUsize = AtomicUsize::new(0);

    fn count_random_tick(_: &mut BlockContext) {
        COUNTED.fetch_add(1, Ordering::SeqCst);
    }

    fn grass_edits(fixture: &Fixture, position: IVec3, seed: u64) -> Vec<(IVec3, i32)> {
        let grass = fixture.id("minecraft:grass_block");
        let mut context = BlockContext::new(&fixture.level, &fixture.blocks, 0, position, grass).with_random_state(seed);
        grass_random_tick(&mut context);
        context.edits
    }

    fn grass_field() -> Fixture {
        let mut fixture = Fixture::new();
        fixture.place(IVec3::new(0, 4, 0), "minecraft:grass_block");
        fixture.place(IVec3::new(1, 4, 0), "minecraft:dirt");
        fixture
    }

    fn flat_generator(blocks: &BlockRegistry) -> FlatGenerator {
        FlatGenerator {
            layers: vec![FlatLayer {
                block_id: blocks.get_block_id("minecraft:stone").unwrap(),
                height: 4,
            }],
            biome: 1,
            air_id: blocks.get_block_id("minecraft:air").unwrap(),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        }
    }

    fn storage_level(path: &std::path::Path, blocks: &BlockRegistry, world_ticks: i64) -> Level {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut level = Level::open(path, "test", 0, blocks, 4);
        level.set_world_state(WorldState { world_ticks, ..WorldState::default() });
        let dimension = level.insert_dimension(DimensionType::Overworld, flat_generator(blocks));
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        level
    }

    #[test]
    fn random_tick_positions_are_deterministic_and_stay_in_the_chunk() {
        let fixture = Fixture::new();
        let chunk = fixture.level.overworld().get_chunk(0, 0).unwrap();
        let solid = chunk.sub_chunks().iter().filter(|sub_chunk| !sub_chunk.is_all_air()).count();
        assert!(solid > 0 && solid < chunk.sub_chunk_count());

        let first = random_tick_positions(&mut RandomTickRng::new(7), chunk, 3, usize::MAX);
        let second = random_tick_positions(&mut RandomTickRng::new(7), chunk, 3, usize::MAX);
        let other = random_tick_positions(&mut RandomTickRng::new(8), chunk, 3, usize::MAX);
        assert_eq!(first, second);
        assert_ne!(first, other);
        assert_eq!(first.len(), solid * 3);
        assert!(first.iter().all(|position| (0..16).contains(&position.x) && (0..16).contains(&position.z)));
        assert!(random_tick_positions(&mut RandomTickRng::new(7), chunk, 0, usize::MAX).is_empty());
        assert!(random_tick_positions(&mut RandomTickRng::new(7), chunk, -2, usize::MAX).is_empty());
    }

    #[test]
    fn random_tick_positions_respect_the_budget_and_each_sub_chunk() {
        let fixture = Fixture::new();
        let chunk = fixture.level.overworld().get_chunk(0, 0).unwrap();
        assert_eq!(random_tick_positions(&mut RandomTickRng::new(1), chunk, 100, 10).len(), 10);

        let positions = random_tick_positions(&mut RandomTickRng::new(1), chunk, 5, usize::MAX);
        let min_y = chunk.min_sub_chunk_y() as i32 * 16;
        let mut per_sub_chunk = HashMap::new();
        for position in &positions {
            *per_sub_chunk.entry((position.y - min_y).div_euclid(16)).or_insert(0) += 1;
        }
        assert!(per_sub_chunk.values().all(|&count| count == 5));
    }

    #[test]
    fn random_tick_budget_caps_the_dispatched_handlers() {
        let mut fixture = Fixture::new();
        let counting = BlockBehavior::default().on_random_tick(count_random_tick);
        fixture.behaviors.register("minecraft:air", counting);
        fixture.behaviors.register("minecraft:stone", counting);
        COUNTED.store(0, Ordering::SeqCst);

        let chunks = vec![(0, (0, 0)); 3];
        let mut rng = RandomTickRng::new(3);
        process_random_ticks(
            &mut fixture.level,
            &fixture.blocks,
            &fixture.behaviors,
            &mut fixture.ticks,
            &mut fixture.updates,
            &mut rng,
            &RandomTickPlan { chunks: &chunks, speed: 5000, now: 1 },
        );
        assert_eq!(COUNTED.load(Ordering::SeqCst), MAX_RANDOM_TICKS_PER_TICK);

        COUNTED.store(0, Ordering::SeqCst);
        process_random_ticks(
            &mut fixture.level,
            &fixture.blocks,
            &fixture.behaviors,
            &mut fixture.ticks,
            &mut fixture.updates,
            &mut rng,
            &RandomTickPlan { chunks: &chunks, speed: 0, now: 2 },
        );
        process_random_ticks(
            &mut fixture.level,
            &fixture.blocks,
            &fixture.behaviors,
            &mut fixture.ticks,
            &mut fixture.updates,
            &mut rng,
            &RandomTickPlan {
                chunks: &[(0, (50, 50))],
                speed: 4,
                now: 3,
            },
        );
        assert_eq!(COUNTED.load(Ordering::SeqCst), 0, "zero speed and unloaded chunks tick nothing");
    }

    #[test]
    fn simulated_chunks_cover_a_circle_around_each_view_without_duplicates() {
        let chunks = simulated_chunks([(0, (0, 0)), (0, (1, 0)), (-1, (0, 0))], 2);
        let overworld: Vec<_> = chunks.iter().filter(|(dimension, _)| *dimension == 0).collect();
        assert_eq!(chunks.len(), overworld.len() + 13);
        assert!(chunks.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(chunks.contains(&(0, (3, 0))));
        assert!(!chunks.contains(&(0, (-2, 2))));
        assert_eq!(simulated_chunks([(0, (5, 5))], 0), vec![(0, (5, 5))]);
        assert!(simulated_chunks([], 4).is_empty());
    }

    #[test]
    fn random_ticking_is_reproducible_from_the_seed() {
        let run = |seed: u64| {
            let mut fixture = Fixture::new();
            for x in 0..8 {
                fixture.place(IVec3::new(x, 4, 0), "minecraft:grass_block");
                fixture.place(IVec3::new(x, 4, 1), "minecraft:dirt");
            }
            let mut rng = RandomTickRng::new(seed);
            for now in 1..=20 {
                process_random_ticks(
                    &mut fixture.level,
                    &fixture.blocks,
                    &fixture.behaviors,
                    &mut fixture.ticks,
                    &mut fixture.updates,
                    &mut rng,
                    &RandomTickPlan {
                        chunks: &[(0, (0, 0))],
                        speed: 4096,
                        now,
                    },
                );
            }
            (0..8).map(|x| fixture.at(x, 4, 1)).collect::<Vec<_>>()
        };
        let fixture = Fixture::new();
        let grass = Some(fixture.id("minecraft:grass_block"));
        assert_eq!(run(11), run(11));
        assert!(run(11).contains(&grass), "dirt next to grass turns to grass");
    }

    #[test]
    fn grass_spreads_to_dirt_with_air_above_only() {
        let fixture = grass_field();
        let grass = fixture.id("minecraft:grass_block");
        let spreads = |fixture: &Fixture| {
            (0..2000u64)
                .filter(|&seed| grass_edits(fixture, IVec3::new(0, 4, 0), seed) == vec![(IVec3::new(1, 4, 0), grass)])
                .count()
        };
        assert!(spreads(&fixture) > 0);

        let mut covered = grass_field();
        covered.place(IVec3::new(1, 5, 0), "minecraft:stone");
        assert_eq!(spreads(&covered), 0);

        let mut not_dirt = Fixture::new();
        not_dirt.place(IVec3::new(0, 4, 0), "minecraft:grass_block");
        not_dirt.place(IVec3::new(1, 4, 0), "minecraft:stone");
        assert_eq!(spreads(&not_dirt), 0);
    }

    #[test]
    fn grass_never_edits_outside_its_neighbourhood() {
        let fixture = grass_field();
        let origin = IVec3::new(0, 4, 0);
        for seed in 0..500 {
            for (target, _) in grass_edits(&fixture, origin, seed) {
                let offset = target - origin;
                assert!(offset.x.abs() <= 1 && offset.z.abs() <= 1 && (-GRASS_SPREAD_DOWN..=GRASS_SPREAD_UP).contains(&offset.y));
            }
        }
    }

    #[test]
    fn grass_dies_under_a_solid_block_but_not_under_light_blocks() {
        let mut fixture = Fixture::new();
        let dirt = fixture.id("minecraft:dirt");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:grass_block");
        fixture.place(IVec3::new(0, 5, 0), "minecraft:stone");
        assert!((0..50).all(|seed| grass_edits(&fixture, IVec3::new(0, 4, 0), seed) == vec![(IVec3::new(0, 4, 0), dirt)]));

        for covering in ["minecraft:oak_leaves", "minecraft:glass", "minecraft:poppy", "minecraft:air"] {
            fixture.place(IVec3::new(0, 5, 0), covering);
            assert!(
                (0..50).all(|seed| grass_edits(&fixture, IVec3::new(0, 4, 0), seed).iter().all(|(_, block)| *block != dirt)),
                "{covering}"
            );
        }
    }

    #[test]
    fn removing_a_chunk_drops_its_ticks_and_ignores_stale_heap_entries() {
        let mut scheduled = ScheduledTicks::default();
        scheduled.schedule(IVec3::new(1, 5, 1), 7, 3);
        scheduled.schedule(IVec3::new(90, 5, 90), 7, 4);
        assert_eq!(scheduled.remove_chunk((0, 0)), 1);
        assert_eq!(scheduled.len(), 1);
        assert!(scheduled.entries_in_chunk((0, 0)).is_empty());
        scheduled.schedule(IVec3::new(1, 5, 1), 7, 10);
        let first = scheduled.pop_due(5).unwrap();
        assert_eq!(first.position, [90, 5, 90]);
        assert!(scheduled.pop_due(5).is_none());
        assert_eq!(scheduled.pop_due(10).unwrap().target, 10);
        assert!(scheduled.is_empty());
    }

    #[test]
    fn dirty_chunk_sync_only_lists_that_chunks_ticks() {
        let mut scheduled = ScheduledTicks::default();
        for x in 0..50 {
            scheduled.schedule(IVec3::new(x * 16, 5, 0), 7, 1);
        }
        scheduled.take_dirty_chunks();
        scheduled.schedule(IVec3::new(3, 6, 3), 7, 2);
        assert_eq!(scheduled.take_dirty_chunks(), vec![(0, 0)]);
        assert_eq!(scheduled.entries_in_chunk((0, 0)).len(), 2);
    }

    #[test]
    fn chunk_events_and_candidate_unloading_follow_the_loaded_set() {
        let mut fixture = Fixture::new();
        let dimension = fixture.level.overworld_mut();
        let events = dimension.chunk_events_since(0).unwrap().to_vec();
        assert!(events.contains(&ChunkEvent::Loaded(0, 0)));
        let cursor = dimension.chunk_event_cursor();
        let mut candidates = HashSet::from([(0, 0), (500, 500)]);
        let report = dimension.unload_candidates(&mut candidates, |_, _| false, 8);
        assert_eq!(report.unloaded, 1);
        assert!(candidates.is_empty());
        assert!(dimension.get_chunk(0, 0).is_none());
        assert_eq!(dimension.chunk_events_since(cursor).unwrap(), [ChunkEvent::Unloaded(0, 0)]);
    }

    #[test]
    fn pending_ticks_follow_the_chunk_snapshot() {
        let mut fixture = Fixture::new();
        let sand = fixture.id("minecraft:sand");
        fixture.place(IVec3::new(2, 10, 3), "minecraft:sand");
        fixture.step(1);
        assert_eq!(fixture.ticks.len(), 1);

        sync_pending_ticks(&mut fixture.level, &mut fixture.ticks);
        let chunk = fixture.level.overworld().get_chunk(0, 0).unwrap();
        assert_eq!(
            chunk.pending_ticks(),
            [PendingTick {
                position: [2, 10, 3],
                block_id: sand,
                time: 1 + GRAVITY_TICK_DELAY
            }]
        );

        fixture.step(1 + GRAVITY_TICK_DELAY);
        sync_pending_ticks(&mut fixture.level, &mut fixture.ticks);
        assert!(fixture.level.overworld().get_chunk(0, 0).unwrap().pending_ticks().is_empty());
    }

    #[test]
    fn pending_ticks_survive_a_reload_rebased_on_the_new_clock() {
        let directory = std::env::temp_dir().join(format!("chorus_pending_ticks_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let sand = blocks.get_block_id("minecraft:sand").unwrap();

        {
            let mut level = storage_level(&directory, &blocks, 100);
            let mut ticks = BlockTicks::default();
            ticks.schedule(0, IVec3::new(4, 9, 5), sand, 130);
            sync_pending_ticks(&mut level, &mut ticks);
            assert_eq!(level.unsaved_count(), 1);
            level.save_blocking();
        }

        let mut level = storage_level(&directory, &blocks, 5000);
        let mut ticks = BlockTicks::default();
        load_pending_ticks(&mut level, &mut ticks);
        assert_eq!(
            ticks.dimension(0).unwrap().entries(),
            vec![ScheduledTick {
                target: 5030,
                sequence: 1,
                position: [4, 9, 5],
                block_id: sand
            }]
        );
        sync_pending_ticks(&mut level, &mut ticks);
        assert_eq!(level.unsaved_count(), 0, "a loaded snapshot matches what is scheduled");
        drop(level);
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn ticks_of_unloaded_chunks_are_pruned() {
        let mut fixture = Fixture::new();
        let glass = fixture.id("minecraft:glass");
        fixture.ticks.schedule(0, IVec3::new(1, 10, 1), glass, 5);
        fixture.ticks.schedule(0, IVec3::new(40, 10, 1), glass, 5);
        prune_unloaded_ticks(&fixture.level, &mut fixture.ticks);
        let remaining = fixture.ticks.dimension(0).unwrap().entries();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].position, [1, 10, 1]);
        assert!(fixture.ticks.schedule(0, IVec3::new(40, 10, 1), glass, 5), "pruned entries can be scheduled again");
    }

    fn fluid_fixture() -> Fixture {
        let mut fixture = Fixture::new();
        let dimension = fixture.level.dimension_mut(0).unwrap();
        for x in -1..=1 {
            for z in -1..=1 {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.loaded_chunks().count() < 9 {
            dimension.tick();
            std::thread::yield_now();
        }
        fixture
    }

    fn run_fluids(fixture: &mut Fixture, from: i64, to: i64) {
        for now in from..=to {
            fixture.step(now);
            let dimension = fixture.level.dimension_mut(0).unwrap();
            let changed: Vec<IVec3> = dimension.tick_fluids().iter().map(|&(position, _)| position).collect();
            for position in changed {
                wake_fluids_around_drain(dimension, position);
            }
        }
    }

    fn liquid_at(fixture: &Fixture, position: IVec3) -> Option<Liquid> {
        fixture.level.dimension(0).unwrap().liquid_at(position)
    }

    #[test]
    fn a_placed_source_spreads_through_the_levels_fluid_ticks() {
        let mut fixture = fluid_fixture();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, "minecraft:water");
        fixture.step(0);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
        run_fluids(&mut fixture, 1, 80);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), Some(Liquid { lava: false, depth: 1 }));
        assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), Some(Liquid { lava: false, depth: 7 }));
        assert_eq!(liquid_at(&fixture, origin + IVec3::NEG_Z * 7), Some(Liquid { lava: false, depth: 7 }));
        assert_eq!(fixture.level.dimension(0).unwrap().pending_fluid_ticks(), 0);
    }

    #[test]
    fn a_pool_dries_up_after_the_source_is_removed() {
        let mut fixture = fluid_fixture();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, "minecraft:water");
        run_fluids(&mut fixture, 0, 80);
        fixture.place(origin, "minecraft:air");
        run_fluids(&mut fixture, 81, 400);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), None);
    }

    #[test]
    fn lava_next_to_water_turns_into_obsidian() {
        let mut fixture = fluid_fixture();
        let origin = IVec3::new(8, 4, 8);
        let obsidian = fixture.id("minecraft:obsidian");
        fixture.place(origin, "minecraft:lava");
        fixture.place(origin + IVec3::X, "minecraft:water");
        run_fluids(&mut fixture, 0, 60);
        assert_eq!(fixture.at(origin.x, origin.y, origin.z), Some(obsidian));
    }

    #[test]
    fn registry_rules_classify_liquids_air_plants_and_stone() {
        let fixture = Fixture::new();
        let rules = FluidRules::from_registry(&fixture.blocks).unwrap();
        assert_eq!(rules.liquid(fixture.id("minecraft:water")), Some(Liquid { lava: false, depth: 0 }));
        assert_eq!(rules.liquid(fixture.id("minecraft:lava")), Some(Liquid { lava: true, depth: 0 }));
        assert!(!rules.cell(fixture.id("minecraft:air")).stops_water);
        assert!(!rules.cell(fixture.id("minecraft:poppy")).stops_water);
        assert!(rules.cell(fixture.id("minecraft:stone")).stops_water);
        assert!(rules.cell(fixture.id("minecraft:stone")).solid);
        for depth in 0..16u8 {
            assert_eq!(rules.liquid(rules.liquid_block(false, depth)), Some(Liquid { lava: false, depth }));
            assert_eq!(rules.liquid(rules.liquid_block(true, depth)), Some(Liquid { lava: true, depth }));
        }
    }
}
