use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::block_component::BlockComponent;
use crate::tick::{DimensionInfo, QueuedTick, random_below};
use glam::IVec3;
use std::cell::Cell;

pub trait UpdateWorld {
    fn block(&self, position: IVec3, layer: usize) -> Option<BlockId>;

    fn has_pending_tick(&self, position: IVec3) -> bool;

    fn is_queued(&self, position: IVec3, tick: QueuedTick, matches: &dyn Fn(Option<i32>) -> bool) -> bool;
}

pub struct UpdateContext<'a> {
    pub registry: &'a BlockRegistry,
    pub block: BlockId,
    pub position: IVec3,
    pub source: IVec3,
    pub dimension: &'a DimensionInfo,
    pub world: &'a dyn UpdateWorld,
    pub random: Cell<u64>,
}

impl UpdateContext<'_> {
    pub fn is_queued(&self, tick: QueuedTick) -> bool {
        let block = self.block;
        self.world
            .is_queued(self.position, tick, &|queued| queued.is_some_and(|queued| self.registry.same_block_type(BlockId(queued), block)))
    }

    pub fn random_below(&self, bound: u32) -> u32 {
        let mut state = self.random.get();
        let value = random_below(&mut state, bound);
        self.random.set(state);
        value
    }
}

#[derive(Clone, Copy, Debug)]
pub enum UpdateComponent {
    Instant,
    Delayed(u64),
    Dynamic(fn(&UpdateContext) -> UpdateReaction),
}

impl BlockComponent for UpdateComponent {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateReaction {
    Run,
    Queue(QueuedTick),
    Ignore,
}

impl UpdateComponent {
    pub fn reaction(&self, context: &UpdateContext) -> UpdateReaction {
        match self {
            Self::Instant => UpdateReaction::Run,
            Self::Delayed(delay) => UpdateReaction::Queue(QueuedTick::scheduled(*delay)),
            Self::Dynamic(reaction) => reaction(context),
        }
    }
}
