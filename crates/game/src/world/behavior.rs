use crate::block::BlockId;
use crate::block::component::gravity_component::GravityComponent;
use crate::block::component::liquid_component::LiquidComponent;
use crate::block::component::neighbor_reaction_component::{BREAK_WHEN_UNSUPPORTED, FALL_WHEN_UNSUPPORTED, NeighborReactionComponent, TRIM_WHEN_UNSUPPORTED};
use crate::block::shape;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::block::tick::{FeedsBubbleColumn, SpreadsOnto};
use crate::block_edit::BlockDestroyed;
use crate::core::config::LevelConfig;
use crate::level::BlockUpdated;
use crate::level::DimensionId;
use crate::level::block_tick::{BlockTicks, RandomTickPlugin, ScheduledTickPlugin, TickCtx};
use crate::level::generator::dimension::Dimension;
use crate::level::tick_world::TickChange;
use crate::level::{DimensionAccessMut, DimensionsMut, LevelStates};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks, PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, Entity, Mut, Res, ResMut, Resource, World};
use bevy_ecs::query::QueryState;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{SystemParam, SystemState};
use glam::IVec3;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use tracing::debug;

pub const MAX_NEIGHBOR_UPDATES_PER_TICK: usize = 1024;
pub const MAX_NEIGHBOR_DEPTH: u32 = 64;
pub const MAX_QUEUED_NEIGHBOR_UPDATES: usize = 16384;
pub const MAX_RANDOM_TICKS_PER_TICK: usize = 8192;

pub const NEIGHBOR_OFFSETS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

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
    pub block: BlockId,
    edits: Vec<(IVec3, BlockId)>,
    schedules: Vec<u64>,
    destroyed: bool,
}

impl NeighborContext<'_> {
    pub fn block_at(&self, position: IVec3) -> Option<BlockId> {
        self.dimension.get_block(position.into(), 0)
    }

    pub fn is_air_at(&self, position: IVec3) -> bool {
        self.block_at(position) == Some(self.registry.air())
    }

    pub fn set_block(&mut self, position: IVec3, block: BlockId) {
        self.edits.push((position, block));
    }

    pub fn break_block(&mut self) {
        self.set_block(self.position, self.registry.air());
    }

    pub fn destroy_block(&mut self) {
        self.break_block();
        self.destroyed = true;
    }

    pub fn schedule(&mut self, delay: u64) {
        self.schedules.push(delay);
    }
}

pub trait NeighborReaction: Send + Sync {
    fn neighbor_changed(&self, context: &mut NeighborContext);
}

impl<F: Fn(&mut NeighborContext) + Send + Sync> NeighborReaction for F {
    fn neighbor_changed(&self, context: &mut NeighborContext) {
        self(context)
    }
}

#[derive(Resource, Clone)]
pub struct NeighborReactions {
    reactions: FxHashMap<String, Arc<dyn NeighborReaction>>,
}

impl Default for NeighborReactions {
    fn default() -> Self {
        let mut reactions = Self { reactions: FxHashMap::default() };
        reactions
            .register(FALL_WHEN_UNSUPPORTED, fall_when_unsupported)
            .register(BREAK_WHEN_UNSUPPORTED, break_when_unsupported)
            .register(TRIM_WHEN_UNSUPPORTED, trim_when_unsupported);
        reactions
    }
}

impl NeighborReactions {
    pub fn register(&mut self, key: impl Into<String>, reaction: impl NeighborReaction + 'static) -> &mut Self {
        self.reactions.insert(key.into(), Arc::new(reaction));
        self
    }

    pub fn get(&self, key: &str) -> Option<&Arc<dyn NeighborReaction>> {
        self.reactions.get(key)
    }
}

fn fall_when_unsupported(context: &mut NeighborContext) {
    if let Some(gravity) = context.registry.component::<GravityComponent>(context.block)
        && context.is_air_at(context.position + IVec3::NEG_Y)
    {
        context.schedule(gravity.delay);
    }
}

pub fn fall(tick: &mut TickCtx, _: &GravityComponent) {
    let air = tick.air();
    let is_air = |tick: &TickCtx, pos: IVec3| tick.at(pos, 0) == Some(air);
    let mut landing = tick.pos() + IVec3::NEG_Y;
    if !is_air(tick, landing) {
        return;
    }
    while is_air(tick, landing + IVec3::NEG_Y) {
        landing += IVec3::NEG_Y;
    }
    let (pos, block) = (tick.pos(), tick.id());
    tick.set(pos, 0, air);
    tick.set(landing, 0, block);
}

fn break_when_unsupported(context: &mut NeighborContext) {
    if !support::is_supported(context.registry, context.block, context.position, |position| context.block_at(position)) {
        context.destroy_block();
    }
}

fn trim_when_unsupported(context: &mut NeighborContext) {
    let Some((bits, held)) = support::held_faces(context.registry, context.block, context.position, |position| context.block_at(position)) else {
        return;
    };
    if held == 0 {
        context.destroy_block();
    } else if let Some(trimmed) = context.registry.with_state(context.block, bits.identifier(), BlockState::Int(held))
        && trimmed != context.block
    {
        context.set_block(context.position, trimmed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborUpdate {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub depth: u32,
}

#[derive(Resource, Default)]
pub struct BlockUpdates {
    queue: VecDeque<NeighborUpdate>,
}

impl BlockUpdates {
    pub fn notify(&mut self, dimension: DimensionId, position: IVec3) {
        self.enqueue(dimension, position, 0);
    }

    fn enqueue(&mut self, dimension: DimensionId, position: IVec3, depth: u32) {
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
    level: &'a mut dyn DimensionAccessMut,
    registry: &'a BlockRegistry,
    reactions: &'a NeighborReactions,
    updates: &'a mut BlockUpdates,
    output: BlockBehaviorOutput,
}

#[derive(Default)]
pub struct BlockBehaviorOutput {
    pub changes: Vec<BlockUpdated>,
    pub destroyed: Vec<BlockDestroyed>,
}

impl Runner<'_> {
    fn run(mut self) -> BlockBehaviorOutput {
        for _ in 0..MAX_NEIGHBOR_UPDATES_PER_TICK {
            let Some(update) = self.updates.pop() else {
                break;
            };
            self.dispatch(update.dimension, update.position, update.depth);
        }
        self.output
    }

    fn dispatch(&mut self, dimension: DimensionId, position: IVec3, depth: u32) {
        let Some(dim) = self.level.dimension(dimension) else {
            return;
        };
        let Some(block) = dim.get_block(position.into(), 0) else {
            return;
        };
        let reactive = self.registry.component::<NeighborReactionComponent>(block);
        let shaped = shape::derives_shape(self.registry, block);
        if reactive.is_none() && !shaped {
            return;
        }
        let mut context = NeighborContext {
            dimension: dim,
            registry: self.registry,
            position,
            block,
            edits: Vec::new(),
            schedules: Vec::new(),
            destroyed: false,
        };
        for reaction in reactive.iter().flat_map(|component| component.reactions.iter()).filter_map(|key| self.reactions.get(key)) {
            reaction.neighbor_changed(&mut context);
        }
        if shaped && !context.destroyed {
            let reshaped = shape::resolve(self.registry, block, position, |cell| context.block_at(cell));
            if reshaped != block {
                context.set_block(position, reshaped);
            }
        }
        let NeighborContext { edits, schedules, destroyed, .. } = context;
        let Some(dim) = self.level.dimension_mut(dimension) else {
            return;
        };
        for delay in schedules {
            dim.schedule_block_tick(self.registry, position, block, delay, 0);
        }
        if destroyed {
            self.output.destroyed.push(BlockDestroyed { dimension, position, block_id: block });
        }
        for (target, block) in edits {
            if dim.set_block(target.into(), 0, block) {
                self.output.changes.push(BlockUpdated {
                    dimension,
                    pos: target.into(),
                    layer: 0,
                    block,
                });
                self.updates.enqueue(dimension, target, depth + 1);
            }
        }
    }
}

fn notify_neighbours(dimension: DimensionId, changes: &[TickChange], updates: &mut BlockUpdates) {
    for change in changes.iter().filter(|change| change.notify) {
        updates.notify(dimension, change.pos);
    }
}

fn block_updates(dimension: DimensionId, changes: &[TickChange]) -> impl Iterator<Item = BlockUpdated> + '_ {
    changes.iter().map(move |change| BlockUpdated {
        dimension,
        pos: change.pos.into(),
        layer: change.layer,
        block: BlockId(change.block),
    })
}

pub fn process_block_behaviors(level: &mut dyn DimensionAccessMut, registry: &BlockRegistry, reactions: &NeighborReactions, updates: &mut BlockUpdates) -> BlockBehaviorOutput {
    Runner {
        level,
        registry,
        reactions,
        updates,
        output: BlockBehaviorOutput::default(),
    }
    .run()
}

#[derive(SystemParam)]
pub struct BlockUpdateParams<'w> {
    registry: Res<'w, BlockRegistry>,
    reactions: Res<'w, NeighborReactions>,
    updates: ResMut<'w, BlockUpdates>,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct FluidFlow;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct FallingBlocks;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct RandomTicks;

fn dimensions_by_id(world: &mut World, dimensions: &mut QueryState<(Entity, &Dimension)>) -> Vec<(DimensionId, Entity)> {
    let mut order: Vec<(DimensionId, Entity)> = dimensions.iter(world).map(|(entity, dimension)| (dimension.id(), entity)).collect();
    order.sort_unstable();
    order
}

fn publish_changes(world: &mut World, id: DimensionId, changes: &[TickChange]) {
    notify_neighbours(id, changes, &mut world.resource_mut::<BlockUpdates>());
    world.write_message_batch(block_updates(id, changes));
}

pub fn run_scheduled_ticks(world: &mut World, dimensions: &mut QueryState<(Entity, &Dimension)>) {
    let order = dimensions_by_id(world, dimensions);
    let per_chunk = world.resource::<LevelConfig>().scheduled_ticks_per_chunk;
    let mut random = *world.resource_mut::<RandomTickRng>().state_mut();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for (id, entity) in order {
            let changes = ticks.run_scheduled(world, entity, per_chunk, &mut random);
            publish_changes(world, id, &changes);
        }
    });
    *world.resource_mut::<RandomTickRng>().state_mut() = random;
}

pub fn run_random_ticks(world: &mut World, dimensions: &mut QueryState<(Entity, &Dimension)>, states: &mut SystemState<LevelStates>) {
    let order = dimensions_by_id(world, dimensions);
    let Ok(levels) = states.get(world) else { return };
    let speeds: Vec<(DimensionId, Entity, i32)> = order.into_iter().map(|(id, entity)| (id, entity, levels.state_or_default(id).rules.random_tick_speed)).collect();
    let mut random = *world.resource_mut::<RandomTickRng>().state_mut();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for (id, entity, speed) in speeds.into_iter().filter(|&(_, _, speed)| speed > 0) {
            let changes = ticks.run_random(world, entity, speed, MAX_RANDOM_TICKS_PER_TICK, &mut random);
            publish_changes(world, id, &changes);
        }
    });
    *world.resource_mut::<RandomTickRng>().state_mut() = random;
}

pub fn run_block_behaviors(mut level: DimensionsMut, params: BlockUpdateParams, mut writer: MessageWriter<BlockUpdated>, mut destroyed: MessageWriter<BlockDestroyed>) {
    let BlockUpdateParams { registry, reactions, mut updates } = params;
    let output = process_block_behaviors(&mut level, &registry, &reactions, &mut updates);
    writer.write_batch(output.changes);
    destroyed.write_batch(output.destroyed);
}

#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockTickSystems;

pub struct BlockBehaviorPlugin;

impl Plugin for BlockBehaviorPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Dimension, FluidFlow>()
            .register_required_components::<Dimension, FallingBlocks>()
            .register_required_components::<Dimension, RandomTicks>()
            .init_resource::<BlockUpdates>()
            .init_resource::<RandomTickRng>()
            .init_resource::<NeighborReactions>()
            .init_resource::<BlockTicks>()
            .add_plugins((
                ScheduledTickPlugin::<GravityComponent>::new(fall).when::<FallingBlocks>(),
                ScheduledTickPlugin::<LiquidComponent>::new(super::fluid::flow).when::<FluidFlow>(),
                ScheduledTickPlugin::<FeedsBubbleColumn>::new(super::fluid::feed_bubble_column).keep_generated(),
                RandomTickPlugin::<SpreadsOnto>::new(super::grass::spread).when::<RandomTicks>(),
            ))
            .add_systems(Blocks, run_random_ticks.in_set(BlockStage::Tick).in_set(BlockTickSystems).before(run_scheduled_ticks))
            .add_systems(Players, run_block_behaviors.in_set(PlayerStage::Move).before(crate::player::movement::MovementStage::Simulate));
    }
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::level::generator::stock::void::VoidGenerator;
    use crate::level::{InLevel, Level};
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn every_dimension_starts_with_its_block_behaviour_switched_on() {
        let mut app = App::new();
        app.add_plugins(BlockBehaviorPlugin);
        let level = app.world_mut().spawn(Level::in_memory("test", 0)).id();
        let generator = VoidGenerator {
            biome: 1,
            air_id: 0,
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        };
        let dimension = app.world_mut().spawn((Dimension::new(DimensionType::Overworld, generator), InLevel(level))).id();
        let dimension = app.world().entity(dimension);
        assert!(dimension.contains::<FluidFlow>() && dimension.contains::<FallingBlocks>() && dimension.contains::<RandomTicks>());
    }

    #[test]
    fn scheduled_ticks_run_up_to_the_configured_count_per_chunk() {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut app = App::new();
        app.add_plugins(BlockBehaviorPlugin).insert_resource(LevelConfig {
            scheduled_ticks_per_chunk: std::num::NonZeroUsize::new(2).unwrap(),
            ..LevelConfig::default()
        });
        let level = app.world_mut().spawn(Level::in_memory("test", 0)).id();
        let generator = VoidGenerator {
            biome: 1,
            air_id: 0,
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        };
        let mut dimension = Dimension::new(DimensionType::Overworld, generator);
        let around: Vec<(i32, i32)> = (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))).collect();
        dimension.request_chunks(&around);
        while around.iter().any(|&(x, z)| dimension.get_chunk(x, z).is_none()) {
            dimension.tick();
            std::thread::yield_now();
        }
        for y in 0..5 {
            assert!(dimension.schedule_tick(IVec3::new(0, y, 0), 1));
        }
        let entity = app.world_mut().spawn((dimension, InLevel(level))).id();
        let mut ran = Vec::new();
        for _ in 0..3 {
            app.world_mut().run_system_once(run_scheduled_ticks).unwrap();
            ran.push(app.world().get::<Dimension>(entity).unwrap().due_ticks().count());
        }
        assert_eq!(ran, [2, 2, 1]);
    }
}
