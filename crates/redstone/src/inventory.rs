use super::entities::{ComparatorOutput, Emission, Emissions, MovingBlock, Note, PistonArm, Staged};
use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::inventory_component::{InsertFrom, InventoryComponent, InventorySharing, ItemRole, SlotAccess};
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::level::block_entity::BlockEntityAt;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use atomicow::CowArc;
use bevy_ecs::prelude::{Component, Query, ResMut};
use bevy_ecs::system::SystemParam;
use chorus_game::inventory::Inventory;
use chorus_game::inventory::container::{ChestPair, Container, StoredExperience};
use chorus_game::world::jukebox::Record;
use chorus_game::world::lectern::Lectern;
use glam::IVec3;

pub trait BlockEntityStore {
    fn container(&self, dimension: DimensionId, position: IVec3) -> Option<&Inventory>;

    fn pair(&self, dimension: DimensionId, position: IVec3) -> Option<ChestPair>;

    fn set_container(&mut self, dimension: DimensionId, position: IVec3, slots: Inventory);

    fn bank_experience(&mut self, dimension: DimensionId, position: IVec3, amount: i32);

    fn record(&self, dimension: DimensionId, position: IVec3) -> Option<&Record>;

    fn lectern(&self, _: DimensionId, _: IVec3) -> Option<&Lectern> {
        None
    }

    fn note(&self, _: DimensionId, _: IVec3) -> Option<Note> {
        None
    }

    fn set_note(&mut self, _: DimensionId, _: IVec3, _: Note) {}

    fn comparator_output(&self, _: DimensionId, _: IVec3) -> Option<i32> {
        None
    }

    fn set_comparator_output(&mut self, _: DimensionId, _: IVec3, _: i32) {}

    fn emitted(&self, _: DimensionId, _: IVec3) -> Option<Emission> {
        None
    }

    fn set_emitted(&mut self, _: DimensionId, _: IVec3, _: Emission) {}

    fn piston(&self, _: DimensionId, _: IVec3) -> Option<&PistonArm> {
        None
    }

    fn set_piston(&mut self, _: DimensionId, _: IVec3, _: PistonArm) {}

    fn moving_block(&self, _: DimensionId, _: IVec3) -> Option<&MovingBlock> {
        None
    }

    fn set_moving_block(&mut self, _: DimensionId, _: IVec3, _: MovingBlock) {}
}

pub struct NoEntities;

impl BlockEntityStore for NoEntities {
    fn container(&self, _: DimensionId, _: IVec3) -> Option<&Inventory> {
        None
    }

    fn pair(&self, _: DimensionId, _: IVec3) -> Option<ChestPair> {
        None
    }

    fn set_container(&mut self, _: DimensionId, _: IVec3, _: Inventory) {}

    fn bank_experience(&mut self, _: DimensionId, _: IVec3, _: i32) {}

    fn record(&self, _: DimensionId, _: IVec3) -> Option<&Record> {
        None
    }

    fn lectern(&self, _: DimensionId, _: IVec3) -> Option<&Lectern> {
        None
    }
}

#[derive(SystemParam)]
pub struct BlockEntityData<'w, 's> {
    at: BlockEntityAt<'w, 's>,
    containers: Query<'w, 's, (&'static mut Container, Option<&'static ChestPair>)>,
    experience: Query<'w, 's, &'static mut StoredExperience>,
    records: Query<'w, 's, &'static Record>,
    lecterns: Query<'w, 's, &'static Lectern>,
    notes: Staging<'w, 's, Note>,
    comparators: Staging<'w, 's, ComparatorOutput>,
    emissions: ResMut<'w, Emissions>,
    pistons: Staging<'w, 's, PistonArm>,
    moving: Staging<'w, 's, MovingBlock>,
}

#[derive(SystemParam)]
pub struct Staging<'w, 's, C: Component> {
    staged: ResMut<'w, Staged<C>>,
    live: Query<'w, 's, &'static C>,
}

impl<C: Component> Staging<'_, '_, C> {
    fn get(&self, at: &BlockEntityAt, dimension: DimensionId, position: IVec3) -> Option<&C> {
        self.staged.0.get(&(dimension, position)).or_else(|| self.live.get(at.get(dimension, position)?).ok())
    }

    fn set(&mut self, dimension: DimensionId, position: IVec3, value: C) {
        self.staged.0.insert((dimension, position), value);
    }
}

impl BlockEntityStore for BlockEntityData<'_, '_> {
    fn container(&self, dimension: DimensionId, position: IVec3) -> Option<&Inventory> {
        self.containers.get(self.at.get(dimension, position)?).ok().map(|(container, _)| &container.slots)
    }

    fn pair(&self, dimension: DimensionId, position: IVec3) -> Option<ChestPair> {
        self.containers.get(self.at.get(dimension, position)?).ok()?.1.copied()
    }

    fn set_container(&mut self, dimension: DimensionId, position: IVec3, slots: Inventory) {
        let Some(entity) = self.at.get(dimension, position) else { return };
        if let Ok((mut container, _)) = self.containers.get_mut(entity) {
            container.slots = slots;
        }
    }

    fn bank_experience(&mut self, dimension: DimensionId, position: IVec3, amount: i32) {
        let Some(entity) = self.at.get(dimension, position) else { return };
        if let Ok(mut stored) = self.experience.get_mut(entity) {
            stored.0 += amount;
        }
    }

    fn record(&self, dimension: DimensionId, position: IVec3) -> Option<&Record> {
        self.records.get(self.at.get(dimension, position)?).ok()
    }

    fn lectern(&self, dimension: DimensionId, position: IVec3) -> Option<&Lectern> {
        self.lecterns.get(self.at.get(dimension, position)?).ok()
    }

    fn note(&self, dimension: DimensionId, position: IVec3) -> Option<Note> {
        self.notes.get(&self.at, dimension, position).copied()
    }

    fn set_note(&mut self, dimension: DimensionId, position: IVec3, note: Note) {
        self.notes.set(dimension, position, note);
    }

    fn comparator_output(&self, dimension: DimensionId, position: IVec3) -> Option<i32> {
        self.comparators.get(&self.at, dimension, position).map(|output| output.0)
    }

    fn emitted(&self, dimension: DimensionId, position: IVec3) -> Option<Emission> {
        self.emissions.0.get(&(dimension, position)).copied()
    }

    fn set_emitted(&mut self, dimension: DimensionId, position: IVec3, emission: Emission) {
        if emission.level == 0 {
            self.emissions.0.remove(&(dimension, position));
        } else {
            self.emissions.0.insert((dimension, position), emission);
        }
    }

    fn set_comparator_output(&mut self, dimension: DimensionId, position: IVec3, signal: i32) {
        self.comparators.set(dimension, position, ComparatorOutput(signal));
    }

    fn piston(&self, dimension: DimensionId, position: IVec3) -> Option<&PistonArm> {
        self.pistons.get(&self.at, dimension, position)
    }

    fn set_piston(&mut self, dimension: DimensionId, position: IVec3, piston: PistonArm) {
        self.pistons.set(dimension, position, piston);
    }

    fn moving_block(&self, dimension: DimensionId, position: IVec3) -> Option<&MovingBlock> {
        self.moving.get(&self.at, dimension, position)
    }

    fn set_moving_block(&mut self, dimension: DimensionId, position: IVec3, moving: MovingBlock) {
        self.moving.set(dimension, position, moving);
    }
}

#[derive(Clone)]
struct Segment {
    position: IVec3,
    offset: usize,
    size: usize,
    banks_experience: bool,
    banked: f32,
}

pub struct Contents {
    segments: Vec<Segment>,
    access: CowArc<'static, [SlotAccess]>,
    slots: Vec<ItemStack>,
    changed: Vec<bool>,
}

const EXPERIENCE_HUNDREDTHS: f32 = 100.0;

fn segment_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<(Segment, InventoryComponent)> {
    let block = level.get_block(dimension, position.into(), 0)?;
    let inventory = blocks.component::<InventoryComponent>(block)?.clone();
    let segment = Segment {
        position,
        offset: 0,
        size: inventory.slots as usize,
        banks_experience: blocks.has_component::<FurnaceComponent>(block),
        banked: 0.0,
    };
    Some((segment, inventory))
}

impl Contents {
    pub fn exists(level: &dyn DimensionAccess, containers: &dyn BlockEntityStore, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
        Self::locate(level, containers, blocks, dimension, position).is_some()
    }

    fn locate(level: &dyn DimensionAccess, containers: &dyn BlockEntityStore, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<(Segment, InventoryComponent)> {
        let (own, inventory) = segment_at(level, blocks, dimension, position)?;
        if inventory.sharing == InventorySharing::PerPlayer {
            return None;
        }
        containers.container(dimension, position)?;
        Some((own, inventory))
    }

    pub fn read(level: &dyn DimensionAccess, containers: &dyn BlockEntityStore, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<Contents> {
        let (own, inventory) = Self::locate(level, containers, blocks, dimension, position)?;
        let partner = containers.pair(dimension, position).filter(|_| inventory.sharing == InventorySharing::Paired).and_then(|pair| {
            containers.container(dimension, pair.partner)?;
            segment_at(level, blocks, dimension, pair.partner).map(|(segment, _)| (segment, pair.lead))
        });
        let segments = match partner {
            Some((partner, own_is_lead)) => {
                let (first, second) = if own_is_lead { (own, partner) } else { (partner, own) };
                let offset = first.size;
                vec![first, Segment { offset, ..second }]
            }
            None => vec![own],
        };
        let total = segments.iter().map(|segment| segment.size).sum();
        let mut slots = vec![ItemStack::air(); total];
        for segment in &segments {
            let Some(stored) = containers.container(dimension, segment.position) else { continue };
            for (slot, stack) in stored.slots().iter().enumerate().take(segment.size) {
                if !stack.is_empty() {
                    slots[segment.offset + slot] = stack.clone();
                }
            }
        }
        Some(Contents {
            segments,
            access: inventory.access.clone(),
            changed: vec![false; total],
            slots,
        })
    }

    pub fn lead(&self) -> IVec3 {
        self.segments[0].position
    }

    pub fn positions(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.segments.iter().map(|segment| segment.position)
    }

    pub fn write(&self, containers: &mut dyn BlockEntityStore, dimension: DimensionId) {
        for segment in &self.segments {
            let range = segment.offset..segment.offset + segment.size;
            if !self.changed[range.clone()].contains(&true) && segment.banked <= 0.0 {
                continue;
            }
            let Some(mut stored) = containers.container(dimension, segment.position).cloned() else { continue };
            for slot in range.clone().filter(|&slot| self.changed[slot]) {
                stored.set(slot - segment.offset, self.slots[slot].clone());
            }
            containers.set_container(dimension, segment.position, stored);
            if segment.banked > 0.0 {
                containers.bank_experience(dimension, segment.position, segment.banked as i32);
            }
        }
    }

    pub fn signal(&self, items: &ItemRegistry) -> u8 {
        let fill: f32 = self
            .slots
            .iter()
            .filter(|stack| !stack.is_empty())
            .map(|stack| f32::from(stack.count) / f32::from(capacity(items, stack)))
            .sum();
        if fill <= 0.0 {
            return 0;
        }
        (fill / self.slots.len() as f32 * 14.0).floor() as u8 + 1
    }

    pub fn removable_slots(&self, from_below: bool) -> impl Iterator<Item = usize> + '_ {
        let removable = move |slot: usize| self.access.is_empty() || (from_below && matches!(self.access.get(slot), Some(SlotAccess::Extract)));
        self.slots.iter().enumerate().filter(move |(slot, stack)| !stack.is_empty() && removable(*slot)).map(|(slot, _)| slot)
    }

    pub fn random_occupied(&self, roll: u64) -> Option<usize> {
        let occupied: Vec<usize> = self.slots.iter().enumerate().filter(|(_, stack)| !stack.is_empty()).map(|(slot, _)| slot).collect();
        (!occupied.is_empty()).then(|| occupied[(roll % occupied.len() as u64) as usize])
    }

    pub fn count_of(&self, id: i16) -> u32 {
        self.slots.iter().filter(|stack| !stack.is_empty() && stack.id == id).map(|stack| u32::from(stack.count)).sum()
    }

    pub fn item(&self, slot: usize) -> Option<&ItemStack> {
        self.slots.get(slot).filter(|stack| !stack.is_empty())
    }

    fn replace(&mut self, slot: usize, stack: ItemStack) {
        self.slots[slot] = stack;
        self.changed[slot] = true;
    }

    pub fn wear_one(&mut self, slot: usize, durability: i32) {
        let Some(mut worn) = self.item(slot).cloned() else {
            return;
        };
        let damage = worn.damage() + 1;
        if damage >= durability {
            self.replace(slot, ItemStack::air());
            return;
        }
        let mut data = worn.data.take().map(|data| *data).unwrap_or_default();
        data.damage = damage;
        self.replace(slot, worn.with_data(Some(data)));
    }

    fn bank_experience(&mut self, slot: usize, hundredths: f32) {
        if let Some(segment) = self.segments.iter_mut().find(|segment| (segment.offset..segment.offset + segment.size).contains(&slot))
            && segment.banks_experience
        {
            segment.banked += hundredths;
        }
    }

    pub fn take_one(&mut self, slot: usize) -> Option<ItemStack> {
        let held = self.item(slot)?.clone();
        let left = ItemStack {
            count: held.count - 1,
            ..held.clone()
        };
        self.replace(slot, if left.count == 0 { ItemStack::air() } else { left });
        Some(ItemStack { count: 1, ..held })
    }

    fn accepts(&self, recipes: &RecipeRegistry, stack: &ItemStack, slot: usize, side: BlockFace) -> bool {
        if self.access.is_empty() {
            return true;
        }
        let Some(SlotAccess::Insert { from, role }) = self.access.get(slot) else {
            return false;
        };
        let entering = match from {
            InsertFrom::Above => side == BlockFace::Up,
            InsertFrom::Beside => side.is_horizontal(),
        };
        entering
            && match role {
                ItemRole::Smeltable => recipes.smelting().recipe(stack.id).is_some(),
                ItemRole::Fuel => recipes.smelting().fuel(stack.id).is_some(),
            }
    }

    pub fn insert_one(&mut self, items: &ItemRegistry, recipes: &RecipeRegistry, stack: &ItemStack, entering: BlockFace) -> bool {
        let merge = self
            .slots
            .iter()
            .enumerate()
            .find(|(slot, existing)| self.accepts(recipes, stack, *slot, entering) && !existing.is_empty() && existing.is_same(stack) && existing.count < capacity(items, existing))
            .map(|(slot, _)| slot);
        let target = merge.or_else(|| {
            self.slots
                .iter()
                .enumerate()
                .find(|(slot, existing)| existing.is_empty() && self.accepts(recipes, stack, *slot, entering))
                .map(|(slot, _)| slot)
        });
        let Some(slot) = target else {
            return false;
        };
        let placed = match self.item(slot) {
            Some(existing) => ItemStack {
                count: existing.count + 1,
                ..existing.clone()
            },
            None => ItemStack { count: 1, ..stack.clone() },
        };
        self.replace(slot, placed);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(ItemStack::is_empty)
    }
}

fn capacity(items: &ItemRegistry, stack: &ItemStack) -> u16 {
    items.max_stack_size(stack.id).clamp(1, 64)
}

pub struct LevelEntities<'a> {
    pub level: &'a dyn DimensionAccess,
    pub containers: &'a mut dyn BlockEntityStore,
}

impl DimensionAccess for LevelEntities<'_> {
    fn dimension(&self, id: DimensionId) -> Option<&crate::level::Dimension> {
        self.level.dimension(id)
    }
}

impl BlockEntityStore for LevelEntities<'_> {
    fn container(&self, dimension: DimensionId, position: IVec3) -> Option<&Inventory> {
        self.containers.container(dimension, position)
    }

    fn pair(&self, dimension: DimensionId, position: IVec3) -> Option<ChestPair> {
        self.containers.pair(dimension, position)
    }

    fn set_container(&mut self, dimension: DimensionId, position: IVec3, slots: Inventory) {
        self.containers.set_container(dimension, position, slots);
    }

    fn bank_experience(&mut self, dimension: DimensionId, position: IVec3, amount: i32) {
        self.containers.bank_experience(dimension, position, amount);
    }

    fn record(&self, dimension: DimensionId, position: IVec3) -> Option<&Record> {
        self.containers.record(dimension, position)
    }

    fn lectern(&self, dimension: DimensionId, position: IVec3) -> Option<&Lectern> {
        self.containers.lectern(dimension, position)
    }

    fn note(&self, dimension: DimensionId, position: IVec3) -> Option<Note> {
        self.containers.note(dimension, position)
    }

    fn set_note(&mut self, dimension: DimensionId, position: IVec3, note: Note) {
        self.containers.set_note(dimension, position, note);
    }

    fn comparator_output(&self, dimension: DimensionId, position: IVec3) -> Option<i32> {
        self.containers.comparator_output(dimension, position)
    }

    fn set_comparator_output(&mut self, dimension: DimensionId, position: IVec3, signal: i32) {
        self.containers.set_comparator_output(dimension, position, signal);
    }

    fn emitted(&self, dimension: DimensionId, position: IVec3) -> Option<Emission> {
        self.containers.emitted(dimension, position)
    }

    fn set_emitted(&mut self, dimension: DimensionId, position: IVec3, emission: Emission) {
        self.containers.set_emitted(dimension, position, emission);
    }

    fn piston(&self, dimension: DimensionId, position: IVec3) -> Option<&PistonArm> {
        self.containers.piston(dimension, position)
    }

    fn set_piston(&mut self, dimension: DimensionId, position: IVec3, piston: PistonArm) {
        self.containers.set_piston(dimension, position, piston);
    }

    fn moving_block(&self, dimension: DimensionId, position: IVec3) -> Option<&MovingBlock> {
        self.containers.moving_block(dimension, position)
    }

    fn set_moving_block(&mut self, dimension: DimensionId, position: IVec3, moving: MovingBlock) {
        self.containers.set_moving_block(dimension, position, moving);
    }
}

pub struct Registries<'a> {
    pub blocks: &'a BlockRegistry,
    pub items: &'a ItemRegistry,
    pub recipes: &'a RecipeRegistry,
}

pub fn move_one<S: DimensionAccess + BlockEntityStore>(
    store: &mut S,
    registries: &Registries,
    dimension: DimensionId,
    from: IVec3,
    to: IVec3,
    entering: BlockFace,
    slot: Option<usize>,
) -> Option<Vec<IVec3>> {
    let mut source = Contents::read(&*store, &*store, registries.blocks, dimension, from)?;
    let mut target = Contents::read(&*store, &*store, registries.blocks, dimension, to)?;
    if source.lead() == target.lead() {
        return None;
    }
    let slots: Vec<usize> = match slot {
        Some(slot) => vec![slot],
        None => source.removable_slots(entering == BlockFace::Up).collect(),
    };
    let slot = slots.into_iter().find(|&slot| {
        source
            .item(slot)
            .cloned()
            .is_some_and(|candidate| target.insert_one(registries.items, registries.recipes, &candidate, entering))
    })?;
    if let Some(taken) = source.take_one(slot) {
        source.bank_experience(slot, registries.recipes.smelting().experience(taken.id) * EXPERIENCE_HUNDREDTHS);
    }
    source.write(store, dimension);
    target.write(store, dimension);
    Some(source.positions().chain(target.positions()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FURNACE_INPUT: usize = 0;
    const FURNACE_FUEL: usize = 1;

    fn item(items: &ItemRegistry, name: &str, count: u16) -> ItemStack {
        ItemStack {
            id: items.get(name).expect("a vanilla item"),
            count,
            ..ItemStack::default()
        }
    }

    fn contents(slots: usize) -> Contents {
        Contents {
            segments: vec![Segment {
                position: IVec3::ZERO,
                offset: 0,
                size: slots,
                banks_experience: false,
                banked: 0.0,
            }],
            access: CowArc::Static(&[]),
            slots: vec![ItemStack::air(); slots],
            changed: vec![false; slots],
        }
    }

    #[test]
    fn an_empty_container_has_no_signal_and_one_item_gives_one() {
        let items = ItemRegistry::vanilla();
        let mut chest = contents(27);
        assert_eq!(chest.signal(&items), 0);
        chest.slots[0] = item(&items, "minecraft:stone", 1);
        assert_eq!(chest.signal(&items), 1);
    }

    #[test]
    fn a_full_container_gives_fifteen() {
        let items = ItemRegistry::vanilla();
        let mut chest = contents(27);
        chest.slots.iter_mut().for_each(|slot| *slot = item(&items, "minecraft:stone", 64));
        assert_eq!(chest.signal(&items), 15);
    }

    #[test]
    fn inserting_merges_before_taking_an_empty_slot() {
        let items = ItemRegistry::vanilla();
        let mut chest = contents(3);
        chest.slots[1] = item(&items, "minecraft:stone", 5);
        assert!(chest.insert_one(&items, &RecipeRegistry::default(), &item(&items, "minecraft:stone", 1), BlockFace::Up));
        assert_eq!(chest.slots[1].count, 6);
        assert!(chest.slots[0].is_empty());
    }

    #[test]
    fn a_full_stack_overflows_into_the_next_slot() {
        let items = ItemRegistry::vanilla();
        let mut chest = contents(2);
        chest.slots[0] = item(&items, "minecraft:stone", 64);
        assert!(chest.insert_one(&items, &RecipeRegistry::default(), &item(&items, "minecraft:stone", 1), BlockFace::Up));
        assert_eq!(chest.slots[1].count, 1);
    }

    #[test]
    fn a_furnace_only_takes_fuel_from_the_side_and_input_from_above() {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        let mut furnace = Contents {
            access: InventoryComponent::furnace().access,
            ..contents(3)
        };
        assert!(furnace.insert_one(&items, &recipes, &item(&items, "minecraft:coal", 1), BlockFace::North));
        assert!(!furnace.slots[FURNACE_FUEL].is_empty());
        assert!(furnace.insert_one(&items, &recipes, &item(&items, "minecraft:iron_ore", 1), BlockFace::Up));
        assert!(!furnace.slots[FURNACE_INPUT].is_empty());
        assert!(!furnace.insert_one(&items, &recipes, &item(&items, "minecraft:stone", 1), BlockFace::Down));
    }
}
