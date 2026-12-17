use super::context::{Shared, TickCtx};
use super::overlay::{Overlay, View, WriteLog};
use super::plugin::ErasedBehavior;
use crate::chunk::Chunk;
use crate::generator::dimension::Dimension;
use crate::tick::PendingTick;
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
        self.refresh(world);
        let dimension = world.get_entity(dimension).ok().filter(|dimension| dimension.contains::<Dimension>())?;
        Some(self.registered.iter().map(|registered| registered.is_switched_on(dimension)).collect())
    }

    fn run(&mut self, world: &mut World, entity: Entity, count: usize, random: &mut u64, select: impl Fn(&Dimension, &BlockRegistry, &Dispatch, usize) -> Option<(IVec3, i32)>) -> CommandQueue {
        let mut commands = CommandQueue::default();
        let Some(enabled) = self.switched_on(world, entity) else { return commands };
        let mut log = WriteLog::default();
        let mut next = 0;
        while next < count {
            let dimension = world.get::<Dimension>(entity).expect("the ticking dimension still exists");
            let registry = world.resource::<BlockRegistry>();
            let found = (next..count).find_map(|index| {
                let (pos, block) = select(dimension, registry, &self.dispatch, index)?;
                let indices = self.dispatch.get(block);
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
            let mut context = TickCtx::new(shared, pos, BlockId(block), splitmix64(random), overlay, &mut commands);
            for &index in indices.iter().filter(|&&index| enabled[index]) {
                self.registered[index].behavior.run(&mut context);
            }
            if !log.writes().is_empty() {
                world.get_mut::<Dimension>(entity).expect("the ticking dimension still exists").commit_tick(&log);
            }
            log.clear();
        }
        commands
    }

    fn update(&mut self, world: &mut World, entity: Entity, pos: IVec3, source: IVec3, random: &mut u64) -> CommandQueue {
        let mut commands = CommandQueue::default();
        let Some(enabled) = self.switched_on(world, entity) else { return commands };
        let dimension = world.get::<Dimension>(entity).expect("the updated dimension exists");
        let registry = world.resource::<BlockRegistry>();
        let Some(block) = dimension.raw_block(pos, 0) else { return commands };
        let Some(update) = registry.component::<UpdateComponent>(BlockId(block)) else {
            return commands;
        };
        let delay = update.delay(&UpdateContext {
            position: pos,
            source,
            dimension: dimension.info(),
        });
        let shared = Shared {
            world,
            registry,
            dimension: dimension.info(),
            entity,
        };
        let mut log = WriteLog::default();
        let mut context = TickCtx::new(shared, pos, BlockId(block), splitmix64(random), Overlay::new(View::Dimension(dimension), &mut log), &mut commands);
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
        if !log.writes().is_empty() {
            world.get_mut::<Dimension>(entity).expect("the updated dimension still exists").commit_tick(&log);
        }
        commands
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

#[derive(Resource, Default)]
pub struct BlockTicks {
    pub(crate) scheduled: Behaviors,
    pub(crate) random: Behaviors,
    positions: Vec<IVec3>,
}

impl BlockTicks {
    pub fn takes_scheduled_ticks(&self, registry: &BlockRegistry, block: BlockId) -> bool {
        self.scheduled.has_data(registry, block)
    }

    pub fn run_scheduled(&mut self, world: &mut World, dimension: Entity, per_chunk: NonZeroUsize, random: &mut u64) -> Vec<TickChange> {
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
        entry.advance_due_ticks(per_chunk);
        if !ticking {
            return finish(world, dimension, CommandQueue::default());
        }
        let count = world.get::<Dimension>(dimension).map_or(0, Dimension::due_tick_count);
        let commands = self.scheduled.run(world, dimension, count, random, |dimension, registry, dispatch, index| {
            let tick = dimension.due_tick(index)?;
            let block = ticking_block(|layer| dimension.raw_block(tick.pos, layer), tick.block, registry, dispatch)?;
            Some((tick.pos, block))
        });
        finish(world, dimension, commands)
    }

    pub fn run_random(&mut self, world: &mut World, dimension: Entity, speed: i32, budget: usize, random: &mut u64) -> Vec<TickChange> {
        if !self.random.switched_on(world, dimension).is_some_and(|enabled| enabled.contains(&true)) {
            return Vec::new();
        }
        let mut positions = std::mem::take(&mut self.positions);
        let entry = world.get::<Dimension>(dimension).expect("the ticking dimension exists");
        entry.select_random_ticks(speed, budget, random, &mut positions);
        let changes = self.run_random_at(world, dimension, &positions, random);
        self.positions = positions;
        changes
    }

    pub fn run_random_at(&mut self, world: &mut World, dimension: Entity, positions: &[IVec3], random: &mut u64) -> Vec<TickChange> {
        if !self.random.switched_on(world, dimension).is_some_and(|enabled| enabled.contains(&true)) || !world.contains_resource::<BlockRegistry>() {
            return Vec::new();
        }
        world.get_mut::<Dimension>(dimension).expect("the ticking dimension exists").begin_ticks();
        let commands = self.random.run(world, dimension, positions.len(), random, |dimension, _, dispatch, index| {
            let pos = positions[index];
            let block = dimension.raw_block(pos, 0)?;
            dispatch.ticks(block).then_some((pos, block))
        });
        finish(world, dimension, commands)
    }

    pub fn run_update(&mut self, world: &mut World, dimension: Entity, pos: IVec3, source: IVec3, random: &mut u64) -> Vec<TickChange> {
        if !world.get_entity(dimension).is_ok_and(|entity| entity.contains::<Dimension>()) || !world.contains_resource::<BlockRegistry>() {
            return Vec::new();
        }
        world.get_mut::<Dimension>(dimension).expect("the updated dimension exists").begin_ticks();
        let commands = self.scheduled.update(world, dimension, pos, source, random);
        finish(world, dimension, commands)
    }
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
