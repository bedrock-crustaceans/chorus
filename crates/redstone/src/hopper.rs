use super::inventory::{BlockEntityStore, Contents, Registries, move_one};
use super::reaction::SignalContext;
use super::table::RedstoneBlocks;
use crate::block::BlockId;
use crate::block::component::hopper_component::HopperComponent;
use crate::core::math::BlockPos;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::Stored;
use crate::level::block_tick::TickCtx;
use crate::level::{Dimension, DimensionAccess, DimensionId};
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bevy_ecs::prelude::{Component, Entity, Message, Res};
use chorus_game::inventory::Inventory;
use chorus_game::inventory::container::{BlockContainerChanged, ChestPair, Container, StoredExperience};
use chorus_game::world::jukebox::Record;
use glam::IVec3;

const TRANSFER_COOLDOWN: &str = "TransferCooldown";

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Collection {
    pub dimension: DimensionId,
    pub hopper: IVec3,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransferCooldown(pub i32);

impl TransferCooldown {
    pub fn load(_: &HopperComponent, stored: &Stored) -> Option<Self> {
        Some(Self(match stored.get(TRANSFER_COOLDOWN) {
            Some(nbtx::Value::Int(cooldown)) => *cooldown,
            _ => 0,
        }))
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(TRANSFER_COOLDOWN.into(), nbtx::Value::Int(self.0));
    }

    pub fn counted_down(self) -> (Self, bool) {
        let left = self.0 - 1;
        if left > 0 { (Self(left), false) } else { (Self(0), true) }
    }
}

pub fn is_redstone_tick(now: u64) -> bool {
    now.is_multiple_of(2)
}

pub fn hopper_changed(cx: &mut SignalContext, hopper: &HopperComponent) {
    let Some(was_locked) = cx.flag(hopper.locked) else {
        return;
    };
    let locked = cx.is_powered();
    if locked != was_locked {
        cx.set_flag(hopper.locked, locked);
    }
}

pub struct HopperStep {
    pub moved: Vec<IVec3>,
    pub collect: bool,
}

pub fn hopper_step<S: DimensionAccess + BlockEntityStore>(store: &mut S, registries: &Registries, dimension: DimensionId, position: IVec3, facing: BlockFace) -> HopperStep {
    let mut moved = Vec::new();
    if let Some(positions) = move_one(store, registries, dimension, position, facing.step(position), facing.get_opposite(), None) {
        moved.extend(positions);
    }
    let above = BlockFace::Up.step(position);
    if let Some(positions) = move_one(store, registries, dimension, above, position, BlockFace::Up, None) {
        moved.extend(positions);
    }
    moved.sort_by_key(|position| (position.x, position.y, position.z));
    moved.dedup();
    let collect = !Contents::exists(&*store, &*store, registries.blocks, dimension, above);
    HopperStep { moved, collect }
}

struct TickContainers<'t, 'a> {
    tick: &'t mut TickCtx<'a>,
}

impl TickContainers<'_, '_> {
    fn entity(&self, position: IVec3) -> Option<Entity> {
        self.tick.block_entity(position)
    }
}

impl DimensionAccess for TickContainers<'_, '_> {
    fn dimension(&self, id: DimensionId) -> Option<&Dimension> {
        self.tick.world().get::<Dimension>(self.tick.dimension_entity()).filter(|dimension| dimension.id() == id)
    }

    fn get_block(&self, dimension: DimensionId, position: BlockPos, layer: usize) -> Option<BlockId> {
        self.dimension(dimension)?;
        self.tick.at(IVec3::from(position), layer)
    }
}

impl BlockEntityStore for TickContainers<'_, '_> {
    fn container(&self, _: DimensionId, position: IVec3) -> Option<&Inventory> {
        self.tick.get::<Container>(self.entity(position)?).map(|container| &container.slots)
    }

    fn pair(&self, _: DimensionId, position: IVec3) -> Option<ChestPair> {
        self.tick.get::<ChestPair>(self.entity(position)?).copied()
    }

    fn set_container(&mut self, _: DimensionId, position: IVec3, slots: Inventory) {
        let Some(entity) = self.entity(position) else { return };
        if let Some(container) = self.tick.get_mut::<Container>(entity) {
            container.slots = slots;
        }
    }

    fn bank_experience(&mut self, _: DimensionId, position: IVec3, amount: i32) {
        let Some(entity) = self.entity(position) else { return };
        if let Some(stored) = self.tick.get_mut::<StoredExperience>(entity) {
            stored.0 += amount;
        }
    }

    fn record(&self, _: DimensionId, position: IVec3) -> Option<&ItemStack> {
        self.tick.get::<Record>(self.entity(position)?).map(|record| &record.disc)
    }
}

pub struct HopperTick {
    pub cooldown: TransferCooldown,
    pub step: Option<HopperStep>,
}

pub fn hopper_tick<S: DimensionAccess + BlockEntityStore>(
    store: &mut S,
    registries: &Registries,
    signals: &RedstoneBlocks,
    dimension: DimensionId,
    position: IVec3,
    block: BlockId,
    now: u64,
    cooldown: TransferCooldown,
) -> HopperTick {
    if !is_redstone_tick(now) {
        return HopperTick { cooldown, step: None };
    }
    let (mut next, due) = cooldown.counted_down();
    let Some(component) = registries.blocks.component::<HopperComponent>(block) else {
        return HopperTick { cooldown, step: None };
    };
    let unlocked = signals.flag(block, component.locked) == Some(false);
    let step = due
        .then_some(signals.signals().get(block).facing)
        .flatten()
        .filter(|_| unlocked)
        .map(|facing| hopper_step(store, registries, dimension, position, facing));
    if step.as_ref().is_some_and(|step| !step.moved.is_empty()) {
        next = TransferCooldown(component.cooldown);
    }
    HopperTick { cooldown: next, step }
}

pub fn transfer(tick: &mut TickCtx, hopper: Entity, cooldown: &TransferCooldown, (items, recipes): (Res<ItemRegistry>, Res<RecipeRegistry>)) {
    let now = tick.world().get::<Dimension>(tick.dimension_entity()).map_or(0, Dimension::now);
    let dimension = DimensionId(tick.dimension().id);
    let (position, block) = (tick.pos(), tick.id());
    let registries = Registries {
        blocks: tick.registry(),
        items: &items,
        recipes: &recipes,
    };
    let signals = tick.resource::<RedstoneBlocks>();
    let HopperTick { cooldown: next, step } = hopper_tick(&mut TickContainers { tick: &mut *tick }, &registries, signals, dimension, position, block, now, *cooldown);
    if let Some(step) = step {
        for moved in step.moved {
            tick.write(BlockContainerChanged {
                dimension_id: dimension,
                position: moved,
            });
        }
        if step.collect {
            tick.write(Collection { dimension, hopper: position });
        }
    }
    if next != *cooldown
        && let Some(cooldown) = tick.get_mut::<TransferCooldown>(hopper)
    {
        *cooldown = next;
    }
}
