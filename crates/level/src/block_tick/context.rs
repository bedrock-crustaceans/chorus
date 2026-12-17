use super::overlay::Overlay;
use super::runner::Dispatch;
use crate::tick_world::supersedes;
use bevy_ecs::prelude::{Commands, Entity, Message, Resource, World};
use bevy_ecs::world::CommandQueue;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::tick::{DimensionInfo, random_below, splitmix64};
use glam::IVec3;

#[derive(Clone, Copy)]
pub(crate) struct Shared<'a> {
    pub world: &'a World,
    pub registry: &'a BlockRegistry,
    pub dispatch: &'a Dispatch,
    pub dimension: &'a DimensionInfo,
    pub entity: Entity,
}

pub(crate) fn ticking_block(read: impl Fn(usize) -> Option<i32>, scheduled: Option<i32>, registry: &BlockRegistry, dispatch: &Dispatch) -> Option<i32> {
    (0..2).find_map(|layer| {
        let block = read(layer)?;
        if scheduled.is_some_and(|scheduled| !registry.same_block_type(BlockId(scheduled), BlockId(block))) {
            return None;
        }
        dispatch.ticks(block).then_some(block)
    })
}

pub struct TickCtx<'a> {
    pos: IVec3,
    id: BlockId,
    random: u64,
    shared: Shared<'a>,
    overlay: Overlay<'a>,
    commands: &'a mut CommandQueue,
}

impl<'a> TickCtx<'a> {
    pub(crate) fn new(shared: Shared<'a>, pos: IVec3, id: BlockId, random: u64, overlay: Overlay<'a>, commands: &'a mut CommandQueue) -> Self {
        Self {
            pos,
            id,
            random,
            shared,
            overlay,
            commands,
        }
    }

    pub(crate) fn touched(&self) -> bool {
        self.overlay.touched()
    }

    pub fn pos(&self) -> IVec3 {
        self.pos
    }

    pub fn id(&self) -> BlockId {
        self.id
    }

    pub fn dimension(&self) -> &'a DimensionInfo {
        self.shared.dimension
    }

    pub fn dimension_entity(&self) -> Entity {
        self.shared.entity
    }

    pub fn air(&self) -> BlockId {
        self.shared.registry.air()
    }

    pub fn registry(&self) -> &'a BlockRegistry {
        self.shared.registry
    }

    pub fn random(&mut self) -> u64 {
        splitmix64(&mut self.random)
    }

    pub fn random_below(&mut self, bound: u32) -> u32 {
        random_below(&mut self.random, bound)
    }

    pub fn raw_brightness(&self, pos: IVec3) -> Option<u8> {
        self.overlay.raw_brightness(pos)
    }

    pub fn at(&self, pos: IVec3, layer: usize) -> Option<BlockId> {
        self.overlay.block(pos, layer).map(BlockId)
    }

    pub fn set(&mut self, pos: IVec3, layer: usize, block: BlockId) -> bool {
        self.write_block(pos, layer, block, true)
    }

    pub fn set_quiet(&mut self, pos: IVec3, layer: usize, block: BlockId) -> bool {
        self.write_block(pos, layer, block, false)
    }

    fn write_block(&mut self, pos: IVec3, layer: usize, block: BlockId, notify: bool) -> bool {
        self.overlay.set(pos, layer, block.raw(), notify)
    }

    pub fn schedule(&mut self, pos: IVec3, delay: u64, priority: i8) -> bool {
        let Shared { registry, dispatch, .. } = self.shared;
        let block = ticking_block(|layer| self.overlay.block(pos, layer), None, registry, dispatch);
        self.overlay.schedule(pos, delay, priority, block, |scheduled| supersedes(registry, scheduled, block))
    }

    pub fn resource<R: Resource>(&self) -> &'a R {
        self.shared.world.resource::<R>()
    }

    pub fn world(&self) -> &'a World {
        self.shared.world
    }

    pub fn write<M: Message>(&mut self, message: M) {
        self.commands.push(move |world: &mut World| {
            world.write_message(message);
        });
    }

    pub fn commands(&mut self) -> Commands<'_, '_> {
        Commands::new(self.commands, self.shared.world)
    }
}
