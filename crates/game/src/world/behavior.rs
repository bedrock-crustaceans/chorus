use crate::block::BlockId;
use crate::block::component::connection_component::ConnectionComponent;
use crate::block::component::gravity_component::GravityComponent;
use crate::block::component::liquid_component::LiquidComponent;
use crate::block::component::stair_corner_component::StairCornerComponent;
use crate::block::component::survival_component::{SurvivalComponent, Unmet};
use crate::block::shape;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::block::tick::{FeedsBubbleColumn, SpreadsOnto};
use crate::block_edit::BlockDestroyed;
use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, RandomTickPlugin, ScheduledTickPlugin, TickCtx};
use crate::level::generator::dimension::Dimension;
use crate::level::tick_world::TickChange;
use crate::level::{BlockUpdated, DimensionId, DimensionIndex, LevelStates};
use crate::schedule::{BlockStage, Blocks, PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, Entity, Mut, Resource, World};
use bevy_ecs::query::QueryState;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemState;
use glam::IVec3;
use std::collections::VecDeque;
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

pub fn survive(tick: &mut TickCtx, survival: &SurvivalComponent) {
    match survival.on_unmet {
        Unmet::Break => break_unsupported(tick),
        Unmet::Trim => trim_unsupported(tick),
        Unmet::Keep => {}
    }
}

fn break_unsupported(tick: &mut TickCtx) {
    let (pos, block) = (tick.pos(), tick.id());
    if !support::is_supported(tick.registry(), block, pos, |cell| tick.at(cell, 0)) {
        destroy(tick);
    }
}

fn trim_unsupported(tick: &mut TickCtx) {
    let (pos, block, registry) = (tick.pos(), tick.id(), tick.registry());
    let Some((bits, held)) = support::held_faces(registry, block, pos, |cell| tick.at(cell, 0)) else {
        return;
    };
    if held == 0 {
        destroy(tick);
    } else if let Some(trimmed) = registry.with_state(block, bits.identifier(), BlockState::Int(held)) {
        tick.set(pos, 0, trimmed);
    }
}

fn destroy(tick: &mut TickCtx) {
    let (pos, block, air) = (tick.pos(), tick.id(), tick.air());
    let Some(dimension) = tick.world().get::<Dimension>(tick.dimension_entity()).map(Dimension::id) else {
        return;
    };
    if tick.set(pos, 0, air) {
        tick.write(BlockDestroyed {
            dimension,
            position: pos,
            block_id: block,
        });
    }
}

pub fn reshape<D>(tick: &mut TickCtx, _: &D) {
    let (pos, block) = (tick.pos(), tick.id());
    if tick.at(pos, 0) != Some(block) {
        return;
    }
    let reshaped = shape::resolve(tick.registry(), block, pos, |cell| tick.at(cell, 0));
    if reshaped != block {
        tick.set(pos, 0, reshaped);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborUpdate {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub source: IVec3,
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
            self.queue.push_back(NeighborUpdate {
                dimension,
                position: target,
                source: position,
                depth,
            });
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

pub fn run_neighbor_updates(world: &mut World) {
    let mut random = *world.resource_mut::<RandomTickRng>().state_mut();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for _ in 0..MAX_NEIGHBOR_UPDATES_PER_TICK {
            let Some(update) = world.resource_mut::<BlockUpdates>().pop() else {
                break;
            };
            let Some(entity) = world.get_resource::<DimensionIndex>().and_then(|index| index.get(update.dimension)) else {
                continue;
            };
            let changes = ticks.run_update(world, entity, update.position, update.source, &mut random);
            if changes.is_empty() {
                continue;
            }
            let mut updates = world.resource_mut::<BlockUpdates>();
            for change in changes.iter().filter(|change| change.notify) {
                updates.enqueue(update.dimension, change.pos, update.depth + 1);
            }
            world.write_message_batch(block_updates(update.dimension, &changes));
        }
    });
    *world.resource_mut::<RandomTickRng>().state_mut() = random;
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
            .init_resource::<BlockTicks>()
            .add_plugins((
                ScheduledTickPlugin::<GravityComponent>::new(fall).when::<FallingBlocks>(),
                ScheduledTickPlugin::<LiquidComponent>::new(super::fluid::flow).when::<FluidFlow>(),
                ScheduledTickPlugin::<FeedsBubbleColumn>::new(super::fluid::feed_bubble_column).keep_generated(),
                ScheduledTickPlugin::<SurvivalComponent>::new(survive),
                ScheduledTickPlugin::<StairCornerComponent>::new(reshape::<StairCornerComponent>),
                ScheduledTickPlugin::<ConnectionComponent>::new(reshape::<ConnectionComponent>),
                RandomTickPlugin::<SpreadsOnto>::new(super::grass::spread).when::<RandomTicks>(),
            ))
            .add_systems(Blocks, run_random_ticks.in_set(BlockStage::Tick).in_set(BlockTickSystems).before(run_scheduled_ticks))
            .add_systems(Players, run_neighbor_updates.in_set(PlayerStage::Move).before(crate::player::movement::MovementStage::Simulate));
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
