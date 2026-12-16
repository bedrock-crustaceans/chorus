use super::engine::Cell;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::inventory_component::{InsertFrom, InventoryComponent, InventorySharing, ItemRole, SlotAccess};
use crate::core::math::enums::block_face::BlockFace;
use crate::item::stack_size::max_stack_size;
use crate::level::DimensionId;
use crate::level::player_data::{StoredItem, StoredSlot, slots_from_nbt, slots_to_nbt};
use crate::level::{DimensionAccess, DimensionAccessMut};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityKey};
use atomicow::CowArc;
use bevy_ecs::prelude::Entity;
use chorus_game::inventory::container::container_from_nbt;
use glam::IVec3;
use nbtx::{Compound, Value};

#[derive(Clone)]
struct Segment {
    position: IVec3,
    offset: usize,
    size: usize,
    entity: Option<BlockEntityComponent>,
    banks_experience: bool,
    banked: f32,
}

pub struct Contents {
    segments: Vec<Segment>,
    access: CowArc<'static, [SlotAccess]>,
    slots: Vec<Option<StoredItem>>,
}

const STORED_EXPERIENCE: &str = "StoredXPInt";
const EXPERIENCE_HUNDREDTHS: f32 = 100.0;

fn same_kind(first: &StoredItem, second: &StoredItem) -> bool {
    first.name == second.name && first.damage == second.damage && first.block == second.block && first.tag == second.tag
}

fn capacity(item: &StoredItem) -> u8 {
    max_stack_size(&item.name).clamp(1, 64) as u8
}

fn pair_partner(tag: &Compound, position: IVec3) -> Option<(IVec3, bool)> {
    let (Some(Value::Int(x)), Some(Value::Int(z))) = (tag.get("pairx".as_bytes()), tag.get("pairz".as_bytes())) else {
        return None;
    };
    let lead = matches!(tag.get("pairlead".as_bytes()), Some(Value::Byte(value)) if *value != 0);
    Some((IVec3::new(*x, position.y, *z), lead))
}

fn entity_tag(level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3) -> Option<&Compound> {
    match level.get_block_entity(dimension, position.into()) {
        Some(Value::Compound(tag)) => Some(tag),
        _ => None,
    }
}

fn segment_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<(Segment, InventoryComponent)> {
    let block = level.get_block(dimension, position.into(), 0)?;
    let inventory = blocks.component::<InventoryComponent>(block)?.clone();
    let segment = Segment {
        position,
        offset: 0,
        size: inventory.slots as usize,
        entity: blocks.component::<BlockEntityComponent>(block).cloned(),
        banks_experience: blocks.has_component::<FurnaceComponent>(block),
        banked: 0.0,
    };
    Some((segment, inventory))
}

impl Contents {
    pub fn read(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<Contents> {
        let (own, inventory) = segment_at(level, blocks, dimension, position)?;
        if inventory.sharing == InventorySharing::PerPlayer {
            return None;
        }
        let partner = entity_tag(level, dimension, position)
            .filter(|_| inventory.sharing == InventorySharing::Paired)
            .and_then(|tag| pair_partner(tag, position))
            .and_then(|(partner, own_is_lead)| segment_at(level, blocks, dimension, partner).map(|(segment, _)| (segment, own_is_lead)));
        let segments = match partner {
            Some((partner, own_is_lead)) => {
                let (first, second) = if own_is_lead { (own, partner) } else { (partner, own) };
                let offset = first.size;
                vec![first, Segment { offset, ..second }]
            }
            None => vec![own],
        };
        let mut slots = vec![None; segments.iter().map(|segment| segment.size).sum()];
        for segment in &segments {
            let stored = entity_tag(level, dimension, segment.position).map(|tag| slots_from_nbt(tag, "Items")).unwrap_or_default();
            for StoredSlot { slot, item } in stored {
                if (slot as usize) < segment.size && item.count > 0 {
                    slots[segment.offset + slot as usize] = Some(item);
                }
            }
        }
        Some(Contents {
            segments,
            access: inventory.access.clone(),
            slots,
        })
    }

    pub fn lead(&self) -> IVec3 {
        self.segments[0].position
    }

    pub fn positions(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.segments.iter().map(|segment| segment.position)
    }

    pub fn write(&self, level: &mut dyn DimensionAccessMut, dimension: DimensionId) {
        for segment in &self.segments {
            let position = segment.position;
            let mut tag = entity_tag(level, dimension, position)
                .cloned()
                .unwrap_or_else(|| segment.entity.as_ref().map_or_else(Compound::new, |entity| entity.base_tag(position.x, position.y, position.z)));
            let stored: Vec<StoredSlot> = self.slots[segment.offset..segment.offset + segment.size]
                .iter()
                .enumerate()
                .filter_map(|(slot, item)| {
                    Some(StoredSlot {
                        slot: slot as u8,
                        item: item.clone()?,
                    })
                })
                .collect();
            tag.insert("Items".into(), slots_to_nbt(&stored));
            if segment.banked > 0.0 {
                let held = match tag.get(STORED_EXPERIENCE.as_bytes()) {
                    Some(Value::Int(value)) => *value,
                    _ => 0,
                };
                tag.insert(STORED_EXPERIENCE.into(), Value::Int((held as f32 + segment.banked) as i32));
            }
            level.set_block_entity(dimension, position.into(), Value::Compound(tag));
        }
    }

    pub fn signal(&self) -> u8 {
        let fill: f32 = self.slots.iter().flatten().map(|item| item.count as f32 / capacity(item) as f32).sum();
        if fill <= 0.0 {
            return 0;
        }
        (fill / self.slots.len() as f32 * 14.0).floor() as u8 + 1
    }

    pub fn removable_slots(&self, from_below: bool) -> impl Iterator<Item = usize> + '_ {
        let removable = move |slot: usize| self.access.is_empty() || (from_below && matches!(self.access.get(slot), Some(SlotAccess::Extract)));
        self.slots.iter().enumerate().filter(move |(slot, item)| item.is_some() && removable(*slot)).map(|(slot, _)| slot)
    }

    pub fn random_occupied(&self, roll: u64) -> Option<usize> {
        let occupied: Vec<usize> = self.slots.iter().enumerate().filter(|(_, item)| item.is_some()).map(|(slot, _)| slot).collect();
        (!occupied.is_empty()).then(|| occupied[(roll % occupied.len() as u64) as usize])
    }

    pub fn count_of(&self, name: &str) -> u32 {
        self.slots.iter().flatten().filter(|item| item.name == name).map(|item| item.count as u32).sum()
    }

    pub fn item(&self, slot: usize) -> Option<&StoredItem> {
        self.slots.get(slot)?.as_ref()
    }

    pub fn wear_one(&mut self, slot: usize, durability: i16) {
        let Some(item) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        item.damage += 1;
        if item.damage >= durability {
            self.slots[slot] = None;
        }
    }

    fn bank_experience(&mut self, slot: usize, hundredths: f32) {
        if let Some(segment) = self.segments.iter_mut().find(|segment| (segment.offset..segment.offset + segment.size).contains(&slot))
            && segment.banks_experience
        {
            segment.banked += hundredths;
        }
    }

    pub fn take_one(&mut self, slot: usize) -> Option<StoredItem> {
        let item = self.slots.get_mut(slot)?.as_mut()?;
        let mut single = item.clone();
        single.count = 1;
        item.count -= 1;
        if item.count == 0 {
            self.slots[slot] = None;
        }
        Some(single)
    }

    fn accepts(&self, items: &ItemRegistry, recipes: &RecipeRegistry, item: &StoredItem, slot: usize, side: BlockFace) -> bool {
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
                ItemRole::Smeltable => recipes.is_smeltable(items, &item.name),
                ItemRole::Fuel => recipes.is_fuel(items, &item.name),
            }
    }

    pub fn insert_one(&mut self, items: &ItemRegistry, recipes: &RecipeRegistry, item: &StoredItem, entering: BlockFace) -> bool {
        let merge = self
            .slots
            .iter()
            .enumerate()
            .find(|(slot, existing)| self.accepts(items, recipes, item, *slot, entering) && existing.as_ref().is_some_and(|existing| same_kind(existing, item) && existing.count < capacity(existing)))
            .map(|(slot, _)| slot);
        let target = merge.or_else(|| {
            self.slots
                .iter()
                .enumerate()
                .find(|(slot, existing)| existing.is_none() && self.accepts(items, recipes, item, *slot, entering))
                .map(|(slot, _)| slot)
        });
        let Some(slot) = target else {
            return false;
        };
        match &mut self.slots[slot] {
            Some(existing) => existing.count += 1,
            empty => {
                let mut single = item.clone();
                single.count = 1;
                *empty = Some(single);
            }
        }
        true
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
}

pub fn move_one(
    level: &mut dyn DimensionAccessMut,
    blocks: &BlockRegistry,
    items: &ItemRegistry,
    recipes: &RecipeRegistry,
    dimension: DimensionId,
    from: IVec3,
    to: IVec3,
    entering: BlockFace,
    slot: Option<usize>,
) -> Option<Vec<IVec3>> {
    let mut source = Contents::read(level, blocks, dimension, from)?;
    let mut target = Contents::read(level, blocks, dimension, to)?;
    if source.lead() == target.lead() {
        return None;
    }
    let slots: Vec<usize> = match slot {
        Some(slot) => vec![slot],
        None => source.removable_slots(entering == BlockFace::Up).collect(),
    };
    let slot = slots
        .into_iter()
        .find(|&slot| source.slots[slot].as_ref().is_some_and(|candidate| target.insert_one(items, recipes, candidate, entering)))?;
    if let Some(taken) = source.take_one(slot) {
        source.bank_experience(slot, recipes.smelting_experience(items, &taken.name) * EXPERIENCE_HUNDREDTHS);
    }
    source.write(level, dimension);
    target.write(level, dimension);
    Some(source.positions().chain(target.positions()).collect())
}

pub fn sync_active_containers(level: &dyn DimensionAccess, blocks: &BlockRegistry, items: &ItemRegistry, active: &mut ActiveBlockEntities, changed: &[Cell]) {
    for &(dimension, position) in changed {
        let key = BlockEntityKey::new(dimension, position);
        if !active.contains(&key) {
            continue;
        }
        let Some(nbt) = level.get_block_entity(dimension, position.into()) else {
            continue;
        };
        let Some(size) = level
            .get_block(dimension, position.into(), 0)
            .and_then(|block| blocks.component::<InventoryComponent>(block))
            .map(|inventory| inventory.slots as usize)
        else {
            continue;
        };
        if let Some(state) = active.state_of_mut(&key)
            && let Some(inventory) = state.inventory_mut()
        {
            *inventory = container_from_nbt(nbt, size, items, &|tag| level.resolve_block_tag(key.dimension, tag));
            state.sync_from_nbt(nbt);
            active.mark_edited(key, Entity::PLACEHOLDER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FURNACE_INPUT: usize = 0;
    const FURNACE_FUEL: usize = 1;

    fn item(name: &str, count: u8) -> StoredItem {
        StoredItem {
            name: name.into(),
            count,
            damage: 0,
            block: None,
            tag: None,
        }
    }

    fn contents(slots: usize) -> Contents {
        Contents {
            segments: vec![Segment {
                position: IVec3::ZERO,
                offset: 0,
                size: slots,
                entity: None,
                banks_experience: false,
                banked: 0.0,
            }],
            access: CowArc::Static(&[]),
            slots: vec![None; slots],
        }
    }

    #[test]
    fn an_empty_container_has_no_signal_and_one_item_gives_one() {
        let mut chest = contents(27);
        assert_eq!(chest.signal(), 0);
        chest.slots[0] = Some(item("minecraft:stone", 1));
        assert_eq!(chest.signal(), 1);
    }

    #[test]
    fn a_full_container_gives_fifteen() {
        let mut chest = contents(27);
        chest.slots.iter_mut().for_each(|slot| *slot = Some(item("minecraft:stone", 64)));
        assert_eq!(chest.signal(), 15);
    }

    #[test]
    fn inserting_merges_before_taking_an_empty_slot() {
        let mut chest = contents(3);
        chest.slots[1] = Some(item("minecraft:stone", 5));
        assert!(chest.insert_one(&ItemRegistry::default(), &RecipeRegistry::default(), &item("minecraft:stone", 1), BlockFace::Up));
        assert_eq!(chest.slots[1].as_ref().map(|stack| stack.count), Some(6));
        assert!(chest.slots[0].is_none());
    }

    #[test]
    fn a_full_stack_overflows_into_the_next_slot() {
        let mut chest = contents(2);
        chest.slots[0] = Some(item("minecraft:stone", 64));
        assert!(chest.insert_one(&ItemRegistry::default(), &RecipeRegistry::default(), &item("minecraft:stone", 1), BlockFace::Up));
        assert_eq!(chest.slots[1].as_ref().map(|stack| stack.count), Some(1));
    }

    #[test]
    fn a_furnace_only_takes_fuel_from_the_side_and_input_from_above() {
        let rules = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&rules);
        let mut furnace = Contents {
            access: InventoryComponent::furnace().access,
            ..contents(3)
        };
        assert!(furnace.insert_one(&rules, &recipes, &item("minecraft:coal", 1), BlockFace::North));
        assert!(furnace.slots[FURNACE_FUEL].is_some());
        assert!(furnace.insert_one(&rules, &recipes, &item("minecraft:iron_ore", 1), BlockFace::Up));
        assert!(furnace.slots[FURNACE_INPUT].is_some());
        assert!(!furnace.insert_one(&rules, &recipes, &item("minecraft:stone", 1), BlockFace::Down));
    }
}
