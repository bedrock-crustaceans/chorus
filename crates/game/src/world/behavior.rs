use crate::block::BlockId;
use crate::block::component::connection_component::ConnectionComponent;
use crate::block::component::drape_component::DrapeComponent;
use crate::block::component::drying_component::DryingComponent;
use crate::block::component::gate_component::GateComponent;
use crate::block::component::gravity_component::GravityComponent;
use crate::block::component::liquid_component::{LiquidComponent, liquid_of};
use crate::block::component::spike_component::SpikeComponent;
use crate::block::component::stair_corner_component::StairCornerComponent;
use crate::block::component::survival_component::{SurvivalComponent, Unmet};
use crate::block::drape::rehang;
use crate::block::drying::dried;
use crate::block::shape;
use crate::block::stacking::other_half;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::block::tick::{FeedsBubbleColumn, SpreadsOnto};
use crate::block_edit::BlockDestroyed;
use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, RandomTickPlugin, ScheduledTickPlugin, TickCtx, TickLimits};
use crate::level::generator::dimension::Dimension;
use crate::level::tick_world::TickChange;
use crate::level::{BlockUpdated, DimensionId, DimensionIndex, LevelEventRequest, LevelSoundRequest, LevelStates};
use crate::schedule::{PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, Entity, Mut, Resource, World};
use bevy_ecs::query::QueryState;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemState;
use glam::IVec3;

pub use crate::level::block_tick::{
    BlockUpdates, MAX_NEIGHBOR_DEPTH, MAX_NEIGHBOR_UPDATES_PER_CHANGE, MAX_NEIGHBOR_UPDATES_PER_TICK, MAX_QUEUED_NEIGHBOR_UPDATES, NEIGHBOR_ORDER, NeighborStep, NeighborUpdate,
};

pub const MAX_RANDOM_TICKS_PER_TICK: usize = 8192;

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
    let (pos, block) = (tick.pos(), tick.id());
    let Some(dimension) = tick.world().get::<Dimension>(tick.dimension_entity()).map(Dimension::id) else {
        return;
    };
    let other = other_half(tick.registry(), block, pos, |cell| tick.at(cell, 0));
    if empty_cell(tick, pos) {
        if let Some(other) = other {
            empty_cell(tick, other);
        }
        tick.write(BlockDestroyed {
            dimension,
            position: pos,
            block_id: block,
        });
    }
}

fn empty_cell(tick: &mut TickCtx, pos: IVec3) -> bool {
    let air = tick.air();
    let liquid = tick.at(pos, 1).filter(|&held| liquid_of(tick.registry(), held).is_some());
    if liquid.is_some() {
        tick.set_quiet(pos, 1, air);
    }
    tick.set(pos, 0, liquid.unwrap_or(air))
}

pub fn dry_out(tick: &mut TickCtx, _: &DryingComponent) {
    let (pos, block) = (tick.pos(), tick.id());
    if tick.at(pos, 0) != Some(block) {
        return;
    }
    if let Some(dried) = dried(tick.registry(), block, pos, |cell, layer| tick.at(cell, layer)).filter(|&dried| dried != block) {
        tick.set(pos, 0, dried);
    }
}

pub fn drape(tick: &mut TickCtx, _: &DrapeComponent) {
    let (pos, block) = (tick.pos(), tick.id());
    if tick.at(pos, 0) != Some(block) {
        return;
    }
    match rehang(tick.registry(), block, pos, |cell| tick.at(cell, 0)) {
        Some(hung) if hung != block => {
            tick.set(pos, 0, hung);
        }
        Some(_) => {}
        None => {
            empty_cell(tick, pos);
        }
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

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CoralDrying;

fn dimensions_by_id(world: &mut World, dimensions: &mut QueryState<(Entity, &Dimension)>) -> Vec<(DimensionId, Entity)> {
    let mut order: Vec<(DimensionId, Entity)> = dimensions.iter(world).map(|(entity, dimension)| (dimension.id(), entity)).collect();
    order.sort_unstable();
    order
}

fn publish_changes(world: &mut World, id: DimensionId, changes: &[TickChange]) {
    world.write_message_batch(block_updates(id, changes));
}

pub fn run_block_ticks(world: &mut World, dimensions: &mut QueryState<(Entity, &Dimension)>, states: &mut SystemState<LevelStates>) {
    let order = dimensions_by_id(world, dimensions);
    let per_chunk = world.resource::<LevelConfig>().scheduled_ticks_per_chunk;
    let limits: Vec<(DimensionId, Entity, TickLimits)> = {
        let levels = states.get(world).ok();
        order
            .into_iter()
            .map(|(id, entity)| {
                let random_speed = levels.as_ref().map_or(0, |levels| levels.state_or_default(id).rules.random_tick_speed);
                (
                    id,
                    entity,
                    TickLimits {
                        per_chunk,
                        random_speed,
                        random_budget: MAX_RANDOM_TICKS_PER_TICK,
                    },
                )
            })
            .collect()
    };
    let mut random = *world.resource_mut::<RandomTickRng>().state_mut();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for (id, entity, limits) in limits {
            let changes = ticks.run(world, entity, limits, &mut random);
            publish_changes(world, id, &changes);
            crate::level::block_entity::reconcile_block_entities(world);
        }
    });
    *world.resource_mut::<RandomTickRng>().state_mut() = random;
}

pub fn run_neighbor_updates(world: &mut World) {
    let mut random = *world.resource_mut::<RandomTickRng>().state_mut();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        world.resource_scope(|world, mut updates: Mut<BlockUpdates>| {
            let mut budget = MAX_NEIGHBOR_UPDATES_PER_TICK;
            while let Some(step) = updates.pop() {
                if matches!(step, NeighborStep::Update(_)) {
                    if budget == 0 {
                        updates.push_step(step);
                        break;
                    }
                    budget -= 1;
                }
                let Some(entity) = world.get_resource::<DimensionIndex>().and_then(|index| index.get(step.dimension())) else {
                    continue;
                };
                let changes = ticks.run_update(world, entity, step, &mut updates, &mut random);
                if !changes.is_empty() {
                    world.write_message_batch(block_updates(step.dimension(), &changes));
                }
            }
            for (dimension, changes) in ticks.flush_pending_writes(world, &mut updates) {
                world.write_message_batch(block_updates(dimension, &changes));
            }
        });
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
            .register_required_components::<Dimension, CoralDrying>()
            .add_message::<LevelEventRequest>()
            .add_message::<LevelSoundRequest>()
            .init_resource::<BlockUpdates>()
            .init_resource::<RandomTickRng>()
            .init_resource::<BlockTicks>()
            .add_plugins((
                ScheduledTickPlugin::<GravityComponent>::new(fall).when::<FallingBlocks>(),
                ScheduledTickPlugin::<LiquidComponent>::new(super::fluid::flow).when::<FluidFlow>(),
                ScheduledTickPlugin::<FeedsBubbleColumn>::new(super::fluid::feed_bubble_column).keep_generated(),
                ScheduledTickPlugin::<SurvivalComponent>::new(survive),
                ScheduledTickPlugin::<StairCornerComponent>::new(reshape::<StairCornerComponent>),
                ScheduledTickPlugin::<SpikeComponent>::new(reshape::<SpikeComponent>),
                ScheduledTickPlugin::<GateComponent>::new(reshape::<GateComponent>),
                ScheduledTickPlugin::<DrapeComponent>::new(drape),
                ScheduledTickPlugin::<DryingComponent>::new(dry_out).when::<CoralDrying>(),
                ScheduledTickPlugin::<ConnectionComponent>::new(reshape::<ConnectionComponent>),
                RandomTickPlugin::<SpreadsOnto>::new(super::grass::spread).when::<RandomTicks>(),
                RandomTickPlugin::<FeedsBubbleColumn>::new(super::fluid::warm_bubble_column).when::<RandomTicks>(),
            ))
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
        assert!(dimension.contains::<FluidFlow>() && dimension.contains::<FallingBlocks>() && dimension.contains::<RandomTicks>() && dimension.contains::<CoralDrying>());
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
            dimension.schedule_tick(IVec3::new(0, y, 0), 1);
        }
        let entity = app.world_mut().spawn((dimension, InLevel(level))).id();
        let mut ran = Vec::new();
        for _ in 0..3 {
            app.world_mut().run_system_once(run_block_ticks).unwrap();
            ran.push(app.world().get::<Dimension>(entity).unwrap().due_ticks().count());
        }
        assert_eq!(ran, [2, 2, 1]);
    }
}
