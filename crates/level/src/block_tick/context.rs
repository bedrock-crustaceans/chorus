use super::overlay::Overlay;
use crate::block_entity::BlockEntityIndex;
use bevy_ecs::component::{Component, Mutable};
use bevy_ecs::prelude::{Commands, Entity, Message, Resource, World};
use bevy_ecs::world::CommandQueue;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::tick::{DimensionInfo, QueuedTick, TickQueue, random_below, splitmix64};
use glam::IVec3;

#[derive(Clone, Copy)]
pub(crate) struct Shared<'a> {
    pub world: &'a World,
    pub registry: &'a BlockRegistry,
    pub dimension: &'a DimensionInfo,
    pub entity: Entity,
}

pub struct TickCtx<'a> {
    pos: IVec3,
    changed_neighbour: Option<IVec3>,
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
            changed_neighbour: None,
            id,
            random,
            shared,
            overlay,
            commands,
        }
    }

    pub(crate) fn changed_by(mut self, neighbour: IVec3) -> Self {
        self.changed_neighbour = Some(neighbour);
        self
    }

    pub fn changed_neighbour(&self) -> Option<IVec3> {
        self.changed_neighbour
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

    pub fn schedule(&mut self, pos: IVec3, block: BlockId, delay: u64, priority: i8) {
        self.schedule_in(TickQueue::Scheduled, pos, block, delay, priority);
    }

    pub fn schedule_random(&mut self, pos: IVec3, block: BlockId, delay: u64, priority: i8) {
        self.schedule_in(TickQueue::Random, pos, block, delay, priority);
    }

    pub fn is_queued(&self, pos: IVec3, block: BlockId, tick: QueuedTick) -> bool {
        let registry = self.registry();
        self.overlay
            .is_queued_at(tick.queue, pos, tick.delay, &|queued| queued.is_some_and(|queued| registry.same_block_type(BlockId(queued), block)))
    }

    pub fn has_pending_tick(&self, pos: IVec3) -> bool {
        self.overlay.has_pending_tick(pos)
    }

    pub(crate) fn schedule_in(&mut self, queue: TickQueue, pos: IVec3, block: BlockId, delay: u64, priority: i8) {
        self.overlay.schedule(queue, pos, delay, priority, Some(block.raw()));
    }

    pub fn block_entity(&self, pos: IVec3) -> Option<Entity> {
        if self.overlay.rewritten(pos) {
            return None;
        }
        self.shared.world.get::<BlockEntityIndex>(self.shared.entity)?.get(pos)
    }

    pub fn get<C: Component>(&self, entity: Entity) -> Option<&C> {
        self.overlay.staged::<C>(entity).or_else(|| self.shared.world.get::<C>(entity))
    }

    pub fn get_mut<C: Component<Mutability = Mutable> + Clone + PartialEq>(&mut self, entity: Entity) -> Option<&mut C> {
        let world = self.shared.world;
        self.overlay.stage::<C>(entity, || world.get::<C>(entity).cloned())
    }

    pub fn idle(&mut self, entity: Entity) {
        self.overlay.idle(entity);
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
