use crate::block::BlockId;
use crate::block::component::gravity_component::GravityComponent;
use crate::block::component::neighbor_reaction_component::{BREAK_WHEN_UNSUPPORTED, FALL_WHEN_UNSUPPORTED, NeighborReactionComponent, TRIM_WHEN_UNSUPPORTED};
use crate::block::shape;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::block::tick::{TickComponent, TickKind};
use crate::block_edit::BlockDestroyed;
use crate::level::BlockUpdated;
use crate::level::DimensionId;
use crate::level::generator::dimension::Dimension;
use crate::level::tick_world::TickChange;
use crate::level::{DimensionAccessMut, DimensionsMut, LevelStates};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks, PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, Has, Query, Res, ResMut, Resource, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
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
    schedules: Vec<(IVec3, u64)>,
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

    pub fn schedule(&mut self, position: IVec3, delay: u64) {
        self.schedules.push((position, delay));
    }

    pub fn schedule_tick(&mut self) {
        if let Some(tick) = self.registry.component::<TickComponent>(self.block) {
            self.schedule(self.position, tick.delay);
        }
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
    if context.registry.component::<GravityComponent>(context.block).is_some() && context.is_air_at(context.position + IVec3::NEG_Y) {
        context.schedule_tick();
    }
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
        for (target, delay) in schedules {
            dim.schedule_block_tick(self.registry, target, Some(delay));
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

fn publish(dimension: DimensionId, changes: &[TickChange], updates: &mut BlockUpdates, writer: &mut MessageWriter<BlockUpdated>) {
    for change in changes {
        if change.notify {
            updates.notify(dimension, change.pos);
        }
    }
    writer.write_batch(changes.iter().map(|change| BlockUpdated {
        dimension,
        pos: change.pos.into(),
        layer: change.layer,
        block: BlockId(change.block),
    }));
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

pub fn run_scheduled_ticks(
    mut dimensions: Query<(&mut Dimension, Has<FluidFlow>, Has<FallingBlocks>)>,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut rng: ResMut<RandomTickRng>,
    mut writer: MessageWriter<BlockUpdated>,
) {
    let mut dimensions: Vec<_> = dimensions.iter_mut().collect();
    dimensions.sort_by_key(|(dimension, ..)| dimension.id());
    for (mut dimension, flows, falls) in dimensions {
        let skipped: Vec<TickKind> = [(!flows).then_some(TickKind::Fluid), (!falls).then_some(TickKind::Falling)].into_iter().flatten().collect();
        let id = dimension.id();
        let changes = dimension.tick_scheduled_except(&registry, rng.state_mut(), &skipped);
        publish(id, changes, &mut updates, &mut writer);
    }
}

pub fn run_random_ticks(
    mut dimensions: Query<&mut Dimension, With<RandomTicks>>,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut rng: ResMut<RandomTickRng>,
    states: LevelStates,
    mut writer: MessageWriter<BlockUpdated>,
) {
    let mut dimensions: Vec<_> = dimensions.iter_mut().collect();
    dimensions.sort_by_key(|dimension| dimension.id());
    for mut dimension in dimensions {
        let id = dimension.id();
        let speed = states.state_or_default(id).rules.random_tick_speed;
        if speed <= 0 {
            continue;
        }
        let changes = dimension.random_ticks(&registry, speed, MAX_RANDOM_TICKS_PER_TICK, rng.state_mut());
        publish(id, changes, &mut updates, &mut writer);
    }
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
}
