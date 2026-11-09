use crate::Tick;
use crate::block::block_id;
use crate::level::BlockUpdatedMessage;
use crate::level::level::Level;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::IVec3;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use tracing::debug;

pub const MAX_SCHEDULED_TICKS_PER_TICK: usize = 256;
pub const MAX_NEIGHBOR_UPDATES_PER_TICK: usize = 1024;
pub const MAX_NEIGHBOR_DEPTH: u32 = 64;
pub const MAX_QUEUED_NEIGHBOR_UPDATES: usize = 16384;
pub const GRAVITY_TICK_DELAY: i64 = 2;

const GRAVITY_IDENTIFIERS: [&str; 3] = [block_id::SAND, block_id::RED_SAND, block_id::GRAVEL];
const GRAVITY_SUFFIXES: [&str; 1] = ["_concrete_powder"];
const SUPPORTED_PLANT_IDENTIFIERS: [&str; 5] = [block_id::DANDELION, block_id::POPPY, block_id::SHORT_GRASS, block_id::TALL_GRASS, block_id::FERN];

const NEIGHBOR_OFFSETS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

pub struct BlockContext<'a> {
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
    level: &'a Level,
    registry: &'a BlockRegistry,
    edits: Vec<(IVec3, i32)>,
    schedules: Vec<(IVec3, i32, i64)>,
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
        }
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
    exact: HashMap<String, BlockBehavior>,
    suffixes: Vec<(String, BlockBehavior)>,
}

impl BlockBehaviors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn vanilla() -> Self {
        let mut behaviors = Self::new();
        let gravity = BlockBehavior::default().on_neighbor_change(gravity_neighbor_change).on_scheduled_tick(gravity_scheduled_tick);
        for identifier in GRAVITY_IDENTIFIERS {
            behaviors.register(identifier, gravity);
        }
        for suffix in GRAVITY_SUFFIXES {
            behaviors.register_suffix(suffix, gravity);
        }
        let plant = BlockBehavior::default().on_neighbor_change(plant_neighbor_change);
        for identifier in SUPPORTED_PLANT_IDENTIFIERS {
            behaviors.register(identifier, plant);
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

#[derive(Default)]
pub struct ScheduledTicks {
    heap: BinaryHeap<Reverse<ScheduledTick>>,
    pending: HashSet<([i32; 3], i32)>,
    sequence: u64,
}

impl ScheduledTicks {
    pub fn schedule(&mut self, position: IVec3, block_id: i32, target: i64) -> bool {
        let position = position.to_array();
        if !self.pending.insert((position, block_id)) {
            return false;
        }
        self.sequence += 1;
        self.heap.push(Reverse(ScheduledTick {
            target,
            sequence: self.sequence,
            position,
            block_id,
        }));
        true
    }

    pub fn pop_due(&mut self, now: i64) -> Option<ScheduledTick> {
        if self.heap.peek()?.0.target > now {
            return None;
        }
        let Reverse(tick) = self.heap.pop()?;
        self.pending.remove(&(tick.position, tick.block_id));
        Some(tick)
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub fn entries(&self) -> Vec<ScheduledTick> {
        let mut entries: Vec<ScheduledTick> = self.heap.iter().map(|Reverse(tick)| *tick).collect();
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
}

struct Runner<'a> {
    level: &'a mut Level,
    registry: &'a BlockRegistry,
    behaviors: &'a BlockBehaviors,
    ticks: &'a mut BlockTicks,
    updates: &'a mut BlockUpdates,
    now: i64,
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
        let Some(behavior) = self.behaviors.for_block(self.registry, block_id) else {
            return;
        };
        let handler = match trigger {
            Trigger::NeighborChange => behavior.on_neighbor_change,
            Trigger::ScheduledTick => behavior.on_scheduled_tick,
        };
        let Some(handler) = handler else {
            return;
        };

        let mut context = BlockContext::new(self.level, self.registry, dimension, position, block_id);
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

pub fn process_block_behaviors(level: &mut Level, registry: &BlockRegistry, behaviors: &BlockBehaviors, ticks: &mut BlockTicks, updates: &mut BlockUpdates, now: i64) -> Vec<BlockUpdatedMessage> {
    Runner {
        level,
        registry,
        behaviors,
        ticks,
        updates,
        now,
        changes: Vec::new(),
    }
    .run()
}

pub fn run_block_behaviors(
    mut level: ResMut<Level>,
    registry: Res<BlockRegistry>,
    behaviors: Res<BlockBehaviors>,
    mut ticks: ResMut<BlockTicks>,
    mut updates: ResMut<BlockUpdates>,
    server_state: Res<ServerState>,
    mut writer: MessageWriter<BlockUpdatedMessage>,
) {
    let changes = process_block_behaviors(&mut level, &registry, &behaviors, &mut ticks, &mut updates, server_state.tick());
    writer.write_batch(changes);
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

fn plant_neighbor_change(context: &mut BlockContext) {
    if context.is_air_at(context.position + IVec3::NEG_Y) {
        context.set_block(context.position, context.air_id());
    }
}

pub struct BlockBehaviorPlugin;

impl Plugin for BlockBehaviorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockTicks>()
            .init_resource::<BlockUpdates>()
            .insert_resource(BlockBehaviors::vanilla())
            .add_systems(Tick, run_block_behaviors.in_set(GameSet::World).after(crate::world::block::handle_block_actions));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::block::tests::flat_level;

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
            Self {
                level,
                blocks,
                behaviors: BlockBehaviors::vanilla(),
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
}
