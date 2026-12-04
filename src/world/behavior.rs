use crate::block::component::gravity_component::GravityComponent;
use crate::block::component::placement_filter_component::PlacementFilterComponent;
use crate::block::tick::TickComponent;
use crate::level::BlockUpdatedMessage;
use crate::level::generator::dimension::Dimension;
use crate::level::level::Level;
use crate::level::tick_world::TickChange;
use crate::level::world_state::WorldState;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks, PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::IVec3;
use std::collections::VecDeque;
use tracing::debug;

pub const MAX_NEIGHBOR_UPDATES_PER_TICK: usize = 1024;
pub const MAX_NEIGHBOR_DEPTH: u32 = 64;
pub const MAX_QUEUED_NEIGHBOR_UPDATES: usize = 16384;
pub const MAX_RANDOM_TICKS_PER_TICK: usize = 8192;

pub(crate) const NEIGHBOR_OFFSETS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

#[derive(Resource, Clone, Debug)]
pub struct RandomTickRng {
    state: u64,
}

impl RandomTickRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn state_mut(&mut self) -> &mut u64 {
        &mut self.state
    }
}

impl Default for RandomTickRng {
    fn default() -> Self {
        Self::new(rand::random())
    }
}

pub struct NeighborContext<'a> {
    pub dimension: &'a Dimension,
    pub registry: &'a BlockRegistry,
    pub position: IVec3,
    pub block: i32,
    edits: Vec<(IVec3, i32)>,
    schedules: Vec<(IVec3, u64)>,
}

impl NeighborContext<'_> {
    pub fn block_at(&self, position: IVec3) -> Option<i32> {
        self.dimension.get_block(position.x, position.y, position.z, 0)
    }

    pub fn is_air_at(&self, position: IVec3) -> bool {
        self.block_at(position) == Some(self.registry.air())
    }

    pub fn set_block(&mut self, position: IVec3, block: i32) {
        self.edits.push((position, block));
    }

    pub fn break_block(&mut self) {
        self.set_block(self.position, self.registry.air());
    }

    pub fn schedule(&mut self, position: IVec3, delay: u64) {
        self.schedules.push((position, delay));
    }

    pub fn schedule_tick(&mut self) {
        if let Some(tick) = self.registry.component::<TickComponent>(self.block) {
            self.schedule(self.position, tick.delay);
        }
    }
}

pub type NeighborHook = fn(&mut NeighborContext);

#[derive(Resource)]
pub struct BlockBehaviors {
    neighbor_hooks: Vec<NeighborHook>,
}

impl Default for BlockBehaviors {
    fn default() -> Self {
        Self {
            neighbor_hooks: vec![fall_when_unsupported, break_when_unsupported],
        }
    }
}

impl BlockBehaviors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_neighbor_update(&mut self, hook: NeighborHook) {
        self.neighbor_hooks.push(hook);
    }
}

fn fall_when_unsupported(context: &mut NeighborContext) {
    if context.registry.component::<GravityComponent>(context.block).is_some() && context.is_air_at(context.position + IVec3::NEG_Y) {
        context.schedule_tick();
    }
}

fn break_when_unsupported(context: &mut NeighborContext) {
    let Some(filter) = context.registry.component::<PlacementFilterComponent>(context.block).filter(|filter| filter.rechecked) else {
        return;
    };
    let supported = filter.supported(|face| {
        let support = context.block_at(context.position - face.normal())?;
        context.registry.get_permutation(support).map(|permutation| permutation.get_identifier())
    });
    if !supported {
        context.break_block();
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

struct Runner<'a> {
    level: &'a mut Level,
    registry: &'a BlockRegistry,
    behaviors: &'a BlockBehaviors,
    updates: &'a mut BlockUpdates,
    changes: Vec<BlockUpdatedMessage>,
}

impl Runner<'_> {
    fn run(mut self) -> Vec<BlockUpdatedMessage> {
        for _ in 0..MAX_NEIGHBOR_UPDATES_PER_TICK {
            let Some(update) = self.updates.pop() else {
                break;
            };
            self.dispatch(update.dimension, update.position, update.depth);
        }
        self.changes
    }

    fn dispatch(&mut self, dimension: i32, position: IVec3, depth: u32) {
        let Some(dim) = self.level.dimension(dimension) else {
            return;
        };
        let Some(block) = dim.get_block(position.x, position.y, position.z, 0) else {
            return;
        };
        let mut context = NeighborContext {
            dimension: dim,
            registry: self.registry,
            position,
            block,
            edits: Vec::new(),
            schedules: Vec::new(),
        };
        for hook in &self.behaviors.neighbor_hooks {
            hook(&mut context);
        }
        let NeighborContext { edits, schedules, .. } = context;
        let Some(dim) = self.level.dimension_mut(dimension) else {
            return;
        };
        for (target, delay) in schedules {
            dim.schedule_block_tick(self.registry, target, Some(delay));
        }
        for (target, block_id) in edits {
            if dim.set_block(target.x, target.y, target.z, 0, block_id) {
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

fn publish(dimension: i32, changes: &[TickChange], updates: &mut BlockUpdates, writer: &mut MessageWriter<BlockUpdatedMessage>) {
    for change in changes {
        if change.notify {
            updates.notify(dimension, change.pos);
        }
    }
    writer.write_batch(changes.iter().map(|change| BlockUpdatedMessage {
        dimension_id: dimension,
        x: change.pos.x,
        y: change.pos.y,
        z: change.pos.z,
        layer: change.layer,
        block_id: change.block,
    }));
}

pub fn process_block_behaviors(level: &mut Level, registry: &BlockRegistry, behaviors: &BlockBehaviors, updates: &mut BlockUpdates) -> Vec<BlockUpdatedMessage> {
    Runner {
        level,
        registry,
        behaviors,
        updates,
        changes: Vec::new(),
    }
    .run()
}

#[derive(SystemParam)]
pub struct BlockUpdateParams<'w> {
    registry: Res<'w, BlockRegistry>,
    behaviors: Res<'w, BlockBehaviors>,
    updates: ResMut<'w, BlockUpdates>,
}

pub fn run_scheduled_ticks(mut level: ResMut<Level>, registry: Res<BlockRegistry>, mut updates: ResMut<BlockUpdates>, mut rng: ResMut<RandomTickRng>, mut writer: MessageWriter<BlockUpdatedMessage>) {
    for dimension in level.dimensions_mut() {
        let id = dimension.id();
        let changes = dimension.tick_scheduled(&registry, rng.state_mut());
        publish(id, changes, &mut updates, &mut writer);
    }
}

pub fn run_random_ticks(
    mut level: ResMut<Level>,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut rng: ResMut<RandomTickRng>,
    world_state: Res<WorldState>,
    mut writer: MessageWriter<BlockUpdatedMessage>,
) {
    let speed = world_state.rules.random_tick_speed;
    if speed <= 0 {
        return;
    }
    for dimension in level.dimensions_mut() {
        let id = dimension.id();
        let changes = dimension.random_ticks(&registry, speed, MAX_RANDOM_TICKS_PER_TICK, rng.state_mut());
        publish(id, changes, &mut updates, &mut writer);
    }
}

pub fn run_block_behaviors(mut level: ResMut<Level>, params: BlockUpdateParams, mut writer: MessageWriter<BlockUpdatedMessage>) {
    let BlockUpdateParams { registry, behaviors, mut updates } = params;
    let changes = process_block_behaviors(&mut level, &registry, &behaviors, &mut updates);
    writer.write_batch(changes);
}

/// Random and scheduled block ticks, in [`BlockStage::Tick`]. Systems that react to ticked blocks run after it.
#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockTickSystems;

pub struct BlockBehaviorPlugin;

impl Plugin for BlockBehaviorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockUpdates>()
            .init_resource::<RandomTickRng>()
            .init_resource::<BlockBehaviors>()
            .add_systems(Blocks, run_random_ticks.in_set(BlockStage::Tick).in_set(BlockTickSystems).before(run_scheduled_ticks))
            .add_systems(Players, run_block_behaviors.in_set(PlayerStage::Move).before(crate::server_auth::movement::MovementStage::Simulate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::component::liquid_detection_component::LiquidType;
    use crate::block::state::block_state::BlockState;
    use crate::block::tick::vanilla::liquid as vanilla_liquid;
    use crate::level::dimension_type::DimensionType;
    use crate::level::generator::dimension::ChunkEvent;
    use crate::server_auth::block::tests::flat_level;
    use crate::worldgen::flat::{FlatGenerator, FlatLayer};
    use std::collections::HashSet;

    struct Fixture {
        level: Level,
        blocks: BlockRegistry,
        behaviors: BlockBehaviors,
        updates: BlockUpdates,
        rng: RandomTickRng,
    }

    fn load_surroundings(dimension: &mut Dimension) {
        for x in -1..=1 {
            for z in -1..=1 {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.loaded_chunks().count() < 9 {
            dimension.tick();
            std::thread::yield_now();
        }
    }

    impl Fixture {
        fn new() -> Self {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
            let mut level = flat_level(&blocks);
            load_surroundings(level.dimension_mut(0).unwrap());
            let mut behaviors = BlockBehaviors::new();
            crate::world::fluid::install(&mut behaviors);
            crate::world::bed::install(&mut behaviors);
            Self {
                level,
                blocks,
                behaviors,
                updates: BlockUpdates::default(),
                rng: RandomTickRng::new(1),
            }
        }

        fn id(&self, identifier: &str) -> i32 {
            self.blocks.get_block_id(identifier).expect(identifier)
        }

        fn at(&self, x: i32, y: i32, z: i32) -> Option<i32> {
            self.level.get_block(0, x, y, z, 0)
        }

        fn put(&mut self, position: IVec3, identifier: &str) {
            let id = self.id(identifier);
            assert!(self.level.dimension_mut(0).unwrap().set_block(position.x, position.y, position.z, 0, id));
        }

        fn place(&mut self, position: IVec3, identifier: &str) {
            self.put(position, identifier);
            self.updates.notify(0, position);
        }

        fn process(&mut self) -> Vec<BlockUpdatedMessage> {
            process_block_behaviors(&mut self.level, &self.blocks, &self.behaviors, &mut self.updates)
        }

        fn advance(&mut self) -> Vec<TickChange> {
            let dimension = self.level.dimension_mut(0).unwrap();
            let changes = dimension.tick_scheduled(&self.blocks, self.rng.state_mut()).to_vec();
            for change in changes.iter().filter(|change| change.notify) {
                self.updates.notify(0, change.pos);
            }
            changes
        }

        fn step(&mut self) -> Vec<TickChange> {
            self.process();
            self.advance()
        }

        fn pending(&self) -> usize {
            self.level.dimension(0).unwrap().pending_ticks()
        }

        fn schedule(&mut self, position: IVec3, delay: u64) -> bool {
            self.level.dimension_mut(0).unwrap().schedule_block_tick(&self.blocks, position, Some(delay))
        }

        fn random_ticks(&mut self, speed: i32) -> Vec<TickChange> {
            let dimension = self.level.dimension_mut(0).unwrap();
            dimension.random_ticks(&self.blocks, speed, MAX_RANDOM_TICKS_PER_TICK, self.rng.state_mut()).to_vec()
        }
    }

    fn tower(context: &mut NeighborContext) {
        if context
            .registry
            .get_permutation(context.block)
            .is_some_and(|permutation| permutation.get_identifier() == "minecraft:glass")
        {
            context.set_block(context.position + IVec3::Y, context.block);
        }
    }

    #[test]
    fn sand_over_air_falls_after_the_delay() {
        let mut fixture = Fixture::new();
        let sand = fixture.id("minecraft:sand");
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");

        fixture.step();
        assert_eq!(fixture.at(0, 10, 0), Some(sand), "waits for the scheduled tick");
        assert_eq!(fixture.pending(), 1);

        let changes = fixture.step();
        assert_eq!(fixture.at(0, 10, 0), Some(air));
        assert_eq!(fixture.at(0, 4, 0), Some(sand), "lands on the stone surface");
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|change| change.notify));
    }

    #[test]
    fn stacked_gravity_blocks_fall_together() {
        let mut fixture = Fixture::new();
        let gravel = fixture.id("minecraft:gravel");
        let powder = fixture.id("minecraft:white_concrete_powder");
        fixture.place(IVec3::new(0, 9, 0), "minecraft:gravel");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:white_concrete_powder");

        for _ in 0..12 {
            fixture.step();
        }
        assert_eq!(fixture.at(0, 4, 0), Some(gravel));
        assert_eq!(fixture.at(0, 5, 0), Some(powder));
        assert_eq!(fixture.at(0, 9, 0), fixture.at(0, 10, 0));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn supported_gravity_block_stays() {
        let mut fixture = Fixture::new();
        let sand = fixture.id("minecraft:sand");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:sand");
        for _ in 0..5 {
            fixture.step();
        }
        assert_eq!(fixture.at(0, 4, 0), Some(sand));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn flower_breaks_when_support_is_removed() {
        let mut fixture = Fixture::new();
        let poppy = fixture.id("minecraft:poppy");
        let air = fixture.id("minecraft:air");
        fixture.put(IVec3::new(0, 3, 0), "minecraft:grass_block");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:poppy");
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(poppy), "supported flower stays");

        fixture.place(IVec3::new(0, 3, 0), "minecraft:air");
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(air));
    }

    #[test]
    fn flower_on_a_block_its_filter_rejects_breaks() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 4, 0), "minecraft:poppy");
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(air));
    }

    #[test]
    fn a_bed_half_breaks_when_its_partner_is_gone() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        let half = |head: bool| {
            fixture
                .blocks
                .get_block_id_with_states(
                    "minecraft:bed",
                    &[("direction", BlockState::Int(0)), ("head_piece_bit", BlockState::Bool(head)), ("occupied_bit", BlockState::Bool(false))],
                )
                .unwrap()
        };
        let (foot, head) = (half(false), half(true));
        let dimension = fixture.level.dimension_mut(0).unwrap();
        assert!(dimension.set_block(0, 4, 0, 0, foot));
        assert!(dimension.set_block(0, 4, 1, 0, head));
        fixture.updates.notify(0, IVec3::new(0, 4, 0));
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(foot), "an intact bed stays");

        fixture.place(IVec3::new(0, 4, 1), "minecraft:air");
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(air));
    }

    #[test]
    fn stale_scheduled_tick_is_ignored() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");
        fixture.step();
        fixture.put(IVec3::new(0, 10, 0), "minecraft:air");
        fixture.step();
        fixture.step();
        assert_eq!(fixture.at(0, 4, 0), Some(air));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn a_position_is_scheduled_once_and_needs_a_tick_component() {
        let mut fixture = Fixture::new();
        let position = IVec3::new(1, 10, 1);
        fixture.put(position, "minecraft:sand");
        assert!(fixture.schedule(position, 4));
        assert!(!fixture.schedule(position, 9));
        assert!(!fixture.schedule(IVec3::new(2, 10, 1), 4), "air has no tick component");
        assert_eq!(fixture.pending(), 1);
    }

    #[test]
    fn a_tick_scheduled_for_another_block_type_is_dropped() {
        let mut fixture = Fixture::new();
        let gravel = fixture.id("minecraft:gravel");
        let position = IVec3::new(1, 10, 1);
        fixture.put(position, "minecraft:sand");
        assert!(fixture.schedule(position, 1));
        fixture.put(position, "minecraft:gravel");
        fixture.step();
        fixture.step();
        assert_eq!(fixture.at(1, 10, 1), Some(gravel));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn another_block_type_replaces_the_pending_tick() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        let position = IVec3::new(1, 10, 1);
        fixture.put(position, "minecraft:sand");
        assert!(fixture.schedule(position, 50));
        fixture.put(position, "minecraft:gravel");
        assert!(fixture.schedule(position, 1));
        assert_eq!(fixture.pending(), 1);
        fixture.step();
        fixture.step();
        assert_eq!(fixture.at(1, 10, 1), Some(air));
    }

    #[test]
    fn scheduled_blocks_outside_the_tick_area_wait_for_it() {
        let mut fixture = Fixture::new();
        let air = fixture.id("minecraft:air");
        let position = IVec3::new(1, 10, 1);
        fixture.level.overworld_mut().set_tick_area(&[(5, 5)], 1);
        fixture.put(position, "minecraft:sand");
        fixture.schedule(position, 1);
        for _ in 0..5 {
            fixture.step();
        }
        assert_eq!(fixture.pending(), 1);
        assert_ne!(fixture.at(1, 10, 1), Some(air));

        fixture.level.overworld_mut().set_tick_area(&[(0, 0)], 1);
        fixture.step();
        assert_eq!(fixture.at(1, 10, 1), Some(air));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn neighbor_chains_stop_at_the_depth_limit() {
        let mut fixture = Fixture::new();
        let glass = fixture.id("minecraft:glass");
        let air = fixture.id("minecraft:air");
        fixture.behaviors.on_neighbor_update(tower);
        let origin = IVec3::new(0, 4, 0);
        fixture.place(origin, "minecraft:glass");

        fixture.step();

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
        fixture.step();
        assert_eq!(fixture.updates.len(), queued - MAX_NEIGHBOR_UPDATES_PER_TICK);
    }

    fn flat_generator(blocks: &BlockRegistry) -> FlatGenerator {
        FlatGenerator {
            layers: vec![FlatLayer {
                block_id: blocks.get_block_id("minecraft:stone").unwrap(),
                height: 4,
            }],
            biome: 1,
            air_id: blocks.air(),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        }
    }

    fn storage_level(path: &std::path::Path, blocks: &BlockRegistry, world_ticks: i64) -> Level {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut level = Level::open(path, "test", 0, blocks, 4);
        level.set_world_state(WorldState { world_ticks, ..WorldState::default() });
        let dimension = level.insert_dimension(DimensionType::Overworld, flat_generator(blocks));
        load_surroundings(dimension);
        level
    }

    fn grass_field(fixture: &mut Fixture) {
        for x in 0..8 {
            fixture.put(IVec3::new(x, 4, 0), "minecraft:grass_block");
            fixture.put(IVec3::new(x, 4, 1), "minecraft:dirt");
        }
    }

    #[test]
    fn random_ticks_spread_grass_inside_the_tick_area_only() {
        let run = |seed: u64, area: (i32, i32)| {
            let mut fixture = Fixture::new();
            grass_field(&mut fixture);
            fixture.level.overworld_mut().set_tick_area(&[area], 1);
            fixture.rng = RandomTickRng::new(seed);
            for _ in 0..20 {
                fixture.random_ticks(4096);
            }
            (0..8).map(|x| fixture.at(x, 4, 1)).collect::<Vec<_>>()
        };
        let grass = Some(Fixture::new().id("minecraft:grass_block"));
        assert_eq!(run(11, (0, 0)), run(11, (0, 0)), "reproducible from the seed");
        assert!(run(11, (0, 0)).contains(&grass), "dirt next to grass turns to grass");
        assert!(!run(11, (50, 50)).contains(&grass), "chunks outside the area do not tick");
    }

    #[test]
    fn only_chunks_with_loaded_neighbours_are_tickable() {
        let mut fixture = Fixture::new();
        fixture.level.overworld_mut().set_tick_area(&[(0, 0)], 1);
        let mut ticking = Vec::new();
        fixture.level.overworld().tickable_chunks(&mut ticking);
        assert_eq!(ticking, vec![(0, 0)]);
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
    fn unloading_a_chunk_forgets_its_ticks() {
        let mut fixture = Fixture::new();
        let dimension = fixture.level.overworld_mut();
        dimension.schedule_tick(IVec3::new(1, 10, 1), 5);
        dimension.schedule_tick(IVec3::new(40, 10, 1), 5);
        assert_eq!(dimension.pending_ticks(), 2);
        let mut candidates = HashSet::from([(0, 0)]);
        dimension.unload_candidates(&mut candidates, |_, _| false, 8);
        assert_eq!(fixture.pending(), 1);
        fixture.level.overworld_mut().request_chunk(0, 0);
        while fixture.level.overworld().get_chunk(0, 0).is_none() {
            fixture.level.overworld_mut().tick();
            std::thread::yield_now();
        }
        assert!(fixture.level.overworld_mut().schedule_tick(IVec3::new(1, 10, 1), 5), "a reloaded chunk can be scheduled again");
    }

    #[test]
    fn pending_ticks_survive_a_reload_with_their_remaining_delay() {
        let directory = std::env::temp_dir().join(format!("chorus_pending_ticks_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let sand = blocks.get_block_id("minecraft:sand").unwrap();
        let air = blocks.air();
        let position = IVec3::new(4, 9, 5);
        let mut random = 1;

        {
            let mut level = storage_level(&directory, &blocks, 100);
            let dimension = level.dimension_mut(0).unwrap();
            assert!(dimension.set_block(position.x, position.y, position.z, 0, sand));
            assert!(dimension.schedule_block_tick(&blocks, position, Some(130)));
            for _ in 0..10 {
                dimension.tick_scheduled(&blocks, &mut random);
            }
            assert_eq!(level.unsaved_count(), 1);
            level.save_blocking();
        }

        let mut level = storage_level(&directory, &blocks, 5000);
        let dimension = level.dimension_mut(0).unwrap();
        assert_eq!(dimension.pending_ticks(), 1);
        for _ in 0..119 {
            dimension.tick_scheduled(&blocks, &mut random);
            assert_eq!(dimension.get_block(position.x, position.y, position.z, 0), Some(sand));
        }
        dimension.tick_scheduled(&blocks, &mut random);
        assert_eq!(dimension.get_block(position.x, position.y, position.z, 0), Some(air), "the sand falls after the remaining 120 ticks");
        drop(level);
        let _ = std::fs::remove_dir_all(&directory);
    }

    fn run_fluids(fixture: &mut Fixture, ticks: usize) {
        for _ in 0..ticks {
            fixture.process();
            let changed = fixture.advance();
            let dimension = fixture.level.dimension_mut(0).unwrap();
            for change in changed {
                crate::world::fluid::wake_fluids_around_drain(dimension, &fixture.blocks, change.pos);
            }
        }
    }

    fn liquid_at(fixture: &Fixture, position: IVec3) -> Option<(LiquidType, u8)> {
        let liquid = crate::world::fluid::liquid_at(fixture.level.dimension(0).unwrap(), &fixture.blocks, position)?;
        Some((liquid.flow.liquid, liquid.depth))
    }

    #[test]
    fn a_placed_source_spreads_through_the_levels_fluid_ticks() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, "minecraft:water");
        fixture.step();
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
        run_fluids(&mut fixture, 80);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), Some((vanilla_liquid::WATER, 1)));
        assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), Some((vanilla_liquid::WATER, 7)));
        assert_eq!(liquid_at(&fixture, origin + IVec3::NEG_Z * 7), Some((vanilla_liquid::WATER, 7)));
        assert_eq!(fixture.pending(), 0);
    }

    #[test]
    fn a_pool_dries_up_after_the_source_is_removed() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        fixture.place(origin, "minecraft:water");
        run_fluids(&mut fixture, 80);
        fixture.place(origin, "minecraft:air");
        run_fluids(&mut fixture, 320);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
        assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), None);
    }

    #[test]
    fn lava_next_to_water_turns_into_obsidian() {
        let mut fixture = Fixture::new();
        let origin = IVec3::new(8, 4, 8);
        let obsidian = fixture.id("minecraft:obsidian");
        fixture.place(origin, "minecraft:lava");
        fixture.place(origin + IVec3::X, "minecraft:water");
        run_fluids(&mut fixture, 60);
        assert_eq!(fixture.at(origin.x, origin.y, origin.z), Some(obsidian));
    }
}
