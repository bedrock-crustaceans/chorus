use super::context::{Shared, TickCtx};
use super::neighbor::{BlockUpdates, MAX_NEIGHBOR_UPDATES_PER_CHANGE, NeighborUpdate};
use super::overlay::{Overlay, View, WriteLog};
use super::plugin::ErasedBehavior;
use crate::block_entity::tick::EntityBehavior;
use crate::block_entity::{BlockEntityIndex, Idle};
use crate::chunk::Chunk;
use crate::generator::dimension::Dimension;
use crate::tick::{ChunkPos, PendingTick};
use crate::tick_world::TickChange;
use bevy_ecs::change_detection::{DetectChanges, Tick};
use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::{Entity, Resource, World};
use bevy_ecs::world::{CommandQueue, EntityRef};
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::update_component::{UpdateComponent, UpdateContext};
use chorus_block::tick::splitmix64;
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::num::NonZeroUsize;
use std::ops::Range;
use tracing::debug;

#[derive(Default)]
pub(crate) struct Dispatch {
    behaviors: FxHashMap<i32, Box<[usize]>>,
}

impl Dispatch {
    pub(crate) fn ticks(&self, block: i32) -> bool {
        self.behaviors.contains_key(&block)
    }

    fn get(&self, block: i32) -> &[usize] {
        self.behaviors.get(&block).map_or(&[], |behaviors| behaviors)
    }
}

struct Registered {
    behavior: Box<dyn ErasedBehavior>,
    switches: Vec<ComponentId>,
    keep_generated: bool,
}

impl Registered {
    fn is_switched_on(&self, dimension: EntityRef) -> bool {
        self.switches.iter().all(|&switch| dimension.contains_id(switch))
    }
}

#[derive(Default)]
pub(crate) struct Behaviors {
    registered: Vec<Registered>,
    dispatch: Dispatch,
    built: Option<Tick>,
}

impl Behaviors {
    pub(crate) fn register(&mut self, behavior: Box<dyn ErasedBehavior>, switches: Vec<ComponentId>, keep_generated: bool) {
        self.registered.push(Registered { behavior, switches, keep_generated });
        self.built = None;
    }

    fn has_data(&self, registry: &BlockRegistry, block: BlockId) -> bool {
        self.registered.iter().any(|registered| registered.behavior.has_data(registry, block))
    }

    fn refresh(&mut self, world: &World) {
        let Some(registry) = world.get_resource_ref::<BlockRegistry>() else { return };
        if self.built == Some(registry.last_changed()) {
            return;
        }
        let mut behaviors: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        for (index, registered) in self.registered.iter().enumerate() {
            for block in registered.behavior.blocks(&registry) {
                behaviors.entry(block.raw()).or_default().push(index);
            }
        }
        self.dispatch.behaviors = behaviors.into_iter().map(|(block, indices)| (block, indices.into_boxed_slice())).collect();
        self.built = Some(registry.last_changed());
    }

    fn switched_on(&mut self, world: &World, dimension: Entity) -> Option<Vec<bool>> {
        let mut enabled = Vec::new();
        self.switched_on_into(world, dimension, &mut enabled).then_some(enabled)
    }

    fn switched_on_into(&mut self, world: &World, dimension: Entity, enabled: &mut Vec<bool>) -> bool {
        self.refresh(world);
        let Some(dimension) = world.get_entity(dimension).ok().filter(|dimension| dimension.contains::<Dimension>()) else {
            return false;
        };
        enabled.clear();
        enabled.extend(self.registered.iter().map(|registered| registered.is_switched_on(dimension)));
        true
    }

    fn update(&mut self, world: &mut World, entity: Entity, enabled: &[bool], pos: IVec3, source: IVec3, random: &mut u64, commands: &mut CommandQueue) {
        let dimension = world.get::<Dimension>(entity).expect("the updated dimension exists");
        let registry = world.resource::<BlockRegistry>();
        let shared = Shared {
            world,
            registry,
            dimension: dimension.info(),
            entity,
        };
        let mut log = WriteLog::default();
        for layer in LAYERS {
            let Some(block) = Overlay::new(View::Dimension(dimension), &mut log).block(pos, layer) else {
                break;
            };
            if layer > 0 && block == registry.air().raw() {
                continue;
            }
            let Some(update) = registry.component::<UpdateComponent>(BlockId(block)) else { continue };
            let delay = update.delay(&UpdateContext {
                registry,
                block: BlockId(block),
                position: pos,
                source,
                dimension: dimension.info(),
            });
            let mut context = TickCtx::new(shared, pos, BlockId(block), splitmix64(random), Overlay::new(View::Dimension(dimension), &mut log), commands);
            match delay {
                Some(delay) => {
                    context.schedule(pos, BlockId(block), delay, 0);
                }
                None => {
                    for &index in self.dispatch.get(block).iter().filter(|&&index| enabled[index]) {
                        self.registered[index].behavior.run(&mut context);
                    }
                }
            }
        }
        if !log.writes().is_empty() {
            world.get_mut::<Dimension>(entity).expect("the updated dimension still exists").commit_tick(&log);
        }
    }

    fn prune_generated(&mut self, world: &mut World, entity: Entity) {
        let dimension = world.get::<Dimension>(entity).expect("the ticking dimension exists");
        if dimension.unpruned_chunks().is_empty() {
            return;
        }
        let shared = Shared {
            world,
            registry: world.resource::<BlockRegistry>(),
            dimension: dimension.info(),
            entity,
        };
        let mut log = WriteLog::default();
        let mut dropped = FxHashSet::default();
        for &(x, z) in dimension.unpruned_chunks() {
            let Some(chunk) = dimension.get_chunk(x, z) else { continue };
            for tick in dimension.pending_ticks_in(x, z) {
                if !keeps_generated(&mut self.registered, &self.dispatch, chunk, tick, shared, &mut log) {
                    dropped.insert(tick.pos);
                }
            }
        }
        world.get_mut::<Dimension>(entity).expect("the ticking dimension exists").drop_generated_ticks(&dropped);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TickLimits {
    pub per_chunk: NonZeroUsize,
    pub random_speed: i32,
    pub random_budget: usize,
}

impl TickLimits {
    pub fn scheduled(per_chunk: NonZeroUsize) -> Self {
        Self {
            per_chunk,
            random_speed: 0,
            random_budget: 0,
        }
    }
}

#[derive(Resource, Default)]
pub struct BlockTicks {
    pub(crate) scheduled: Behaviors,
    pub(crate) random: Behaviors,
    pub(crate) entities: Vec<EntityBehavior>,
    chunks: Vec<ChunkPos>,
    positions: Vec<IVec3>,
    block_entities: Vec<(IVec3, Entity)>,
    switches: Vec<bool>,
}

#[derive(Clone, Copy)]
enum Set {
    Scheduled,
    Random,
}

impl BlockTicks {
    fn tick(
        &mut self,
        world: &mut World,
        entity: Entity,
        set: Set,
        enabled: &[bool],
        reacting: &[bool],
        indices: Range<usize>,
        updates: &mut Option<BlockUpdates>,
        random: &mut u64,
        commands: &mut CommandQueue,
        select: impl Fn(&Dimension, &BlockRegistry, &Dispatch, usize) -> Option<(IVec3, i32)>,
    ) {
        let mut log = WriteLog::default();
        let mut next = indices.start;
        while next < indices.end {
            let behaviors = match set {
                Set::Scheduled => &mut self.scheduled,
                Set::Random => &mut self.random,
            };
            let dimension = world.get::<Dimension>(entity).expect("the ticking dimension still exists");
            let registry = world.resource::<BlockRegistry>();
            let found = (next..indices.end).find_map(|index| {
                let (pos, block) = select(dimension, registry, &behaviors.dispatch, index)?;
                let indices = behaviors.dispatch.get(block);
                indices.iter().any(|&behavior| enabled[behavior]).then_some((index, pos, block, indices))
            });
            let Some((index, pos, block, indices)) = found else { break };
            next = index + 1;
            let shared = Shared {
                world,
                registry,
                dimension: dimension.info(),
                entity,
            };
            let overlay = Overlay::new(View::Dimension(dimension), &mut log);
            let mut context = TickCtx::new(shared, pos, BlockId(block), splitmix64(random), overlay, commands);
            for &index in indices.iter().filter(|&&index| enabled[index]) {
                behaviors.registered[index].behavior.run(&mut context);
            }
            if !log.writes().is_empty() {
                let mut dimension = world.get_mut::<Dimension>(entity).expect("the ticking dimension still exists");
                let from = dimension.tick_changes().len();
                dimension.commit_tick(&log);
                if let Some(updates) = updates.as_mut() {
                    self.react(world, entity, reacting, from, updates, random, commands);
                }
            }
            log.clear();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_block_entities(
        &mut self,
        world: &mut World,
        dimension: Entity,
        enabled: &[bool],
        reacting: &[bool],
        chunk: ChunkPos,
        updates: &mut Option<BlockUpdates>,
        random: &mut u64,
        commands: &mut CommandQueue,
    ) {
        let mut found = std::mem::take(&mut self.block_entities);
        found.clear();
        if let Some(index) = world.get::<BlockEntityIndex>(dimension) {
            found.extend(index.in_chunk(chunk));
        }
        let mut log = WriteLog::default();
        for &(pos, entity) in &found {
            for behavior in 0..self.entities.len() {
                if !enabled[behavior] {
                    continue;
                }
                let Ok(target) = world.get_entity(entity) else { break };
                if target.contains::<Idle>() {
                    break;
                }
                if !target.contains_id(self.entities[behavior].component) {
                    continue;
                }
                let entry = world.get::<Dimension>(dimension).expect("the ticking dimension exists");
                if entry.has_block_swap(pos) {
                    break;
                }
                let Some(block) = entry.raw_block(pos, 0) else { break };
                let shared = Shared {
                    world,
                    registry: world.resource::<BlockRegistry>(),
                    dimension: entry.info(),
                    entity: dimension,
                };
                let mut context = TickCtx::new(shared, pos, BlockId(block), splitmix64(random), Overlay::new(View::Dimension(entry), &mut log), commands);
                self.entities[behavior].behavior.run(&mut context, entity);
                if log.has_staged() {
                    log.commit_staged(world);
                }
                if !log.writes().is_empty() {
                    let mut entry = world.get_mut::<Dimension>(dimension).expect("the ticking dimension still exists");
                    let from = entry.tick_changes().len();
                    entry.commit_tick(&log);
                    if let Some(updates) = updates.as_mut() {
                        self.react(world, dimension, reacting, from, updates, random, commands);
                    }
                }
                log.clear();
            }
        }
        self.block_entities = found;
    }

    fn react(&mut self, world: &mut World, entity: Entity, enabled: &[bool], from: usize, updates: &mut BlockUpdates, random: &mut u64, commands: &mut CommandQueue) {
        let floor = updates.pending();
        let dimension = world.get::<Dimension>(entity).expect("the ticking dimension still exists");
        updates.push_changes(dimension.id(), notified(&dimension.tick_changes()[from..]), 0);
        for _ in 0..MAX_NEIGHBOR_UPDATES_PER_CHANGE {
            if updates.pending() <= floor {
                return;
            }
            let Some(update) = updates.pop() else { return };
            self.update(world, entity, enabled, update, updates, random, commands);
        }
        debug!("neighbor updates of one change ran past {MAX_NEIGHBOR_UPDATES_PER_CHANGE}; the rest wait for the next drain");
    }

    fn update(&mut self, world: &mut World, entity: Entity, enabled: &[bool], update: NeighborUpdate, updates: &mut BlockUpdates, random: &mut u64, commands: &mut CommandQueue) {
        let from = world.get::<Dimension>(entity).map_or(0, |dimension| dimension.tick_changes().len());
        self.scheduled.update(world, entity, enabled, update.position, update.source, random, commands);
        let dimension = world.get::<Dimension>(entity).expect("the updated dimension still exists");
        updates.push_changes(update.dimension, notified(&dimension.tick_changes()[from..]), update.depth + 1);
    }

    pub fn takes_scheduled_ticks(&self, registry: &BlockRegistry, block: BlockId) -> bool {
        self.scheduled.has_data(registry, block)
    }

    pub fn run(&mut self, world: &mut World, dimension: Entity, limits: TickLimits, random: &mut u64) -> Vec<TickChange> {
        self.scheduled.refresh(world);
        if !world.get_entity(dimension).is_ok_and(|entity| entity.contains::<Dimension>()) {
            return Vec::new();
        }
        let ticking = world.contains_resource::<BlockRegistry>();
        if ticking {
            self.scheduled.prune_generated(world, dimension);
        }
        let mut entry = world.get_mut::<Dimension>(dimension).expect("the ticking dimension exists");
        entry.begin_ticks();
        entry.advance_due_ticks(limits.per_chunk, random);
        let mut commands = CommandQueue::default();
        if !ticking {
            return finish(world, dimension, commands);
        }
        let entities_on = entities_switched_on(&self.entities, world, dimension);
        let Some(scheduled_on) = self.scheduled.switched_on(world, dimension) else {
            return finish(world, dimension, commands);
        };
        let random_on = self.random.switched_on(world, dimension).filter(|enabled| limits.random_speed > 0 && enabled.contains(&true));
        let mut chunks = std::mem::take(&mut self.chunks);
        let mut positions = std::mem::take(&mut self.positions);
        world.get::<Dimension>(dimension).expect("the ticking dimension exists").tickable_chunks(&mut chunks);
        let mut updates = world.remove_resource::<BlockUpdates>();
        let mut budget = limits.random_budget;
        for &chunk in &chunks {
            if let Some(enabled) = &random_on
                && budget > 0
            {
                world
                    .get::<Dimension>(dimension)
                    .expect("the ticking dimension exists")
                    .select_random_ticks(chunk, limits.random_speed, budget, random, &mut positions);
                budget -= positions.len();
                self.tick(
                    world,
                    dimension,
                    Set::Random,
                    enabled,
                    &scheduled_on,
                    0..positions.len(),
                    &mut updates,
                    random,
                    &mut commands,
                    |dimension, _, dispatch, index| random_tick_block(dimension, dispatch, positions[index]),
                );
            }
            let due = world.get::<Dimension>(dimension).expect("the ticking dimension exists").due_ticks_in(chunk);
            self.tick(
                world,
                dimension,
                Set::Scheduled,
                &scheduled_on,
                &scheduled_on,
                due,
                &mut updates,
                random,
                &mut commands,
                scheduled_tick_block,
            );
            if entities_on.contains(&true) {
                self.tick_block_entities(world, dimension, &entities_on, &scheduled_on, chunk, &mut updates, random, &mut commands);
            }
        }
        if let Some(updates) = updates {
            world.insert_resource(updates);
        }
        self.chunks = chunks;
        self.positions = positions;
        finish(world, dimension, commands)
    }

    pub fn run_random_at(&mut self, world: &mut World, dimension: Entity, positions: &[IVec3], random: &mut u64) -> Vec<TickChange> {
        let Some(enabled) = self.random.switched_on(world, dimension).filter(|enabled| enabled.contains(&true)) else {
            return Vec::new();
        };
        if !world.contains_resource::<BlockRegistry>() {
            return Vec::new();
        }
        let reacting = self.scheduled.switched_on(world, dimension).unwrap_or_default();
        world.get_mut::<Dimension>(dimension).expect("the ticking dimension exists").begin_ticks();
        let mut commands = CommandQueue::default();
        let mut updates = world.remove_resource::<BlockUpdates>();
        self.tick(
            world,
            dimension,
            Set::Random,
            &enabled,
            &reacting,
            0..positions.len(),
            &mut updates,
            random,
            &mut commands,
            |dimension, _, dispatch, index| random_tick_block(dimension, dispatch, positions[index]),
        );
        if let Some(updates) = updates {
            world.insert_resource(updates);
        }
        finish(world, dimension, commands)
    }

    pub fn run_update(&mut self, world: &mut World, dimension: Entity, update: NeighborUpdate, updates: &mut BlockUpdates, random: &mut u64) -> Vec<TickChange> {
        if !world.get_entity(dimension).is_ok_and(|entity| entity.contains::<Dimension>()) || !world.contains_resource::<BlockRegistry>() {
            return Vec::new();
        }
        world.get_mut::<Dimension>(dimension).expect("the updated dimension exists").begin_ticks();
        let mut commands = CommandQueue::default();
        let mut enabled = std::mem::take(&mut self.switches);
        if self.scheduled.switched_on_into(world, dimension, &mut enabled) {
            self.update(world, dimension, &enabled, update, updates, random, &mut commands);
        }
        self.switches = enabled;
        finish(world, dimension, commands)
    }
}

fn entities_switched_on(entities: &[EntityBehavior], world: &World, dimension: Entity) -> Vec<bool> {
    let Ok(dimension) = world.get_entity(dimension) else { return Vec::new() };
    entities.iter().map(|entity| entity.switches.iter().all(|&switch| dimension.contains_id(switch))).collect()
}

fn random_tick_block(dimension: &Dimension, dispatch: &Dispatch, pos: IVec3) -> Option<(IVec3, i32)> {
    let block = dimension.raw_block(pos, 0)?;
    dispatch.ticks(block).then_some((pos, block))
}

fn scheduled_tick_block(dimension: &Dimension, registry: &BlockRegistry, dispatch: &Dispatch, index: usize) -> Option<(IVec3, i32)> {
    let tick = dimension.due_tick(index)?;
    let block = ticking_block(|layer| dimension.raw_block(tick.pos, layer), tick.block, registry, dispatch)?;
    Some((tick.pos, block))
}

fn notified(changes: &[TickChange]) -> impl DoubleEndedIterator<Item = IVec3> + '_ {
    changes.iter().filter(|change| change.notify).map(|change| change.pos)
}

fn finish(world: &mut World, dimension: Entity, mut commands: CommandQueue) -> Vec<TickChange> {
    let changes = world.get_mut::<Dimension>(dimension).expect("the ticking dimension still exists").finish_ticks().to_vec();
    commands.apply(world);
    changes
}

fn keeps_generated(behaviors: &mut [Registered], dispatch: &Dispatch, chunk: &Chunk, tick: PendingTick, shared: Shared, log: &mut WriteLog) -> bool {
    let pos = tick.pos;
    let (local_x, local_z) = (pos.x & 15, pos.z & 15);
    if !(1..=14).contains(&local_x) || !(1..=14).contains(&local_z) {
        return true;
    }
    let view = View::Chunk(chunk);
    let Some(block) = ticking_block(|layer| view.block(pos, layer), tick.block, shared.registry, dispatch) else {
        return false;
    };
    let indices = dispatch.get(block);
    if indices.iter().any(|&index| behaviors[index].keep_generated) {
        return true;
    }
    log.clear();
    let mut discarded = CommandQueue::default();
    let mut context = TickCtx::new(shared, pos, BlockId(block), 0, Overlay::new(view, log), &mut discarded);
    for &index in indices {
        behaviors[index].behavior.run(&mut context);
    }
    context.touched()
}

const LAYERS: [usize; 2] = [0, 1];
const LIQUID_FIRST: [usize; 2] = [1, 0];

pub(crate) fn ticking_block(read: impl Fn(usize) -> Option<i32>, scheduled: Option<i32>, registry: &BlockRegistry, dispatch: &Dispatch) -> Option<i32> {
    match scheduled {
        Some(scheduled) => LAYERS
            .into_iter()
            .find_map(|layer| read(layer).filter(|&block| registry.same_block_type(BlockId(scheduled), BlockId(block)) && dispatch.ticks(block))),
        None => LIQUID_FIRST.into_iter().find_map(|layer| read(layer).filter(|&block| dispatch.ticks(block))),
    }
}
