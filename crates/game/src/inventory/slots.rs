use crate::inventory::stack_request::{Container, SlotAddress};
use crate::item::item_stack::ItemStack;
use crate::item::recipe::{self, GRID_SIZE};
use bevy_ecs::prelude::Component;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::atomic::{AtomicI32, Ordering};

pub const MAIN_SIZE: usize = 36;
pub const HOTBAR_SIZE: usize = 9;
pub const OFFHAND_SIZE: usize = 1;
pub const ARMOR_SIZE: usize = 4;
pub const UI_SIZE: usize = 57;
pub const UI_CURSOR: usize = 0;
pub const UI_SMALL_GRID: Range<usize> = 28..32;
pub const UI_LARGE_GRID: Range<usize> = 32..41;
pub const UI_CRAFTING: Range<usize> = 28..41;
pub const MAX_STACK_SIZE: u16 = 64;
const REMEMBERED_REQUEST_SLOTS: usize = 64;

static NEXT_STACK_ID: AtomicI32 = AtomicI32::new(1);

/// Stack ids start at 1 - zero is reserved for empty slots.
fn fresh_stack_id() -> i32 {
    NEXT_STACK_ID.fetch_add(1, Ordering::Relaxed).max(1)
}

#[derive(Clone)]
pub struct Inventory {
    slots: Vec<ItemStack>,
    stack_ids: Vec<i32>,
    dirty: BTreeSet<usize>,
}

impl Inventory {
    pub fn new(size: usize) -> Self {
        Self {
            slots: vec![ItemStack::air(); size],
            stack_ids: vec![0; size],
            dirty: BTreeSet::new(),
        }
    }

    /// Identifies what a slot holds across item stack requests. It changes whenever the stack does.
    pub fn stack_id(&self, slot: usize) -> i32 {
        self.stack_ids.get(slot).copied().unwrap_or(0)
    }

    fn set_stack_id(&mut self, slot: usize, stack_id: i32) {
        if self.stack_ids[slot] != stack_id {
            self.stack_ids[slot] = stack_id;
            self.dirty.insert(slot);
        }
    }

    fn renew(&mut self, slot: usize) {
        let stack_id = if self.slots[slot].is_empty() { 0 } else { fresh_stack_id() };
        self.set_stack_id(slot, stack_id);
    }

    pub fn dirty_slots(&self) -> &BTreeSet<usize> {
        &self.dirty
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub fn resend(&mut self, slot: usize) {
        if slot < self.slots.len() {
            self.dirty.insert(slot);
        }
    }

    pub fn clean_slot(&mut self, slot: usize) {
        self.dirty.remove(&slot);
    }

    pub fn clean(&mut self) {
        self.dirty.clear();
    }

    pub fn size(&self) -> usize {
        self.slots.len()
    }

    pub fn joined(first: &Inventory, second: &Inventory) -> Inventory {
        Inventory {
            slots: first.slots.iter().chain(&second.slots).cloned().collect(),
            stack_ids: first.stack_ids.iter().chain(&second.stack_ids).copied().collect(),
            dirty: BTreeSet::new(),
        }
    }

    pub fn segment(&self, start: usize, len: usize) -> Inventory {
        let end = (start + len).min(self.slots.len());
        let start = start.min(end);
        Inventory {
            slots: self.slots[start..end].to_vec(),
            stack_ids: self.stack_ids[start..end].to_vec(),
            dirty: BTreeSet::new(),
        }
    }

    pub fn slots(&self) -> &[ItemStack] {
        &self.slots
    }

    pub fn get(&self, slot: usize) -> Option<&ItemStack> {
        self.slots.get(slot)
    }

    pub fn set(&mut self, slot: usize, item: ItemStack) -> bool {
        match self.slots.get_mut(slot) {
            Some(existing) => {
                *existing = item;
                self.renew(slot);
                true
            }
            None => false,
        }
    }

    /// Finds the first slot holding the same item, ignoring how many are stacked in it.
    pub fn first(&self, item: &ItemStack) -> Option<usize> {
        self.slots.iter().position(|slot| slot.is_same(item))
    }

    pub fn first_empty(&self) -> Option<usize> {
        self.slots.iter().position(ItemStack::is_empty)
    }

    /// Merges into matching stacks first, then fills empty slots. Nothing is added unless all of it fits.
    pub fn add(&mut self, item: ItemStack, max_stack: u16) -> bool {
        let free: u32 = self
            .slots
            .iter()
            .map(|slot| match slot {
                slot if slot.is_empty() => max_stack as u32,
                slot if slot.is_same(&item) => max_stack.saturating_sub(slot.count) as u32,
                _ => 0,
            })
            .sum();
        if free < item.count as u32 {
            return false;
        }

        let mut remaining = item.count;
        for index in 0..self.slots.len() {
            if remaining == 0 {
                break;
            }

            let slot = &mut self.slots[index];
            if slot.is_empty() || !slot.is_same(&item) {
                continue;
            }

            let moved = max_stack.saturating_sub(slot.count).min(remaining);
            if moved > 0 {
                slot.count += moved;
                remaining -= moved;
                self.renew(index);
            }
        }

        for index in 0..self.slots.len() {
            if remaining == 0 {
                break;
            }
            if !self.slots[index].is_empty() {
                continue;
            }

            let moved = remaining.min(max_stack);
            self.slots[index] = ItemStack { count: moved, ..item.clone() };
            self.renew(index);
            remaining -= moved;
        }

        true
    }

    pub fn take_all(&mut self) -> Vec<ItemStack> {
        let taken = self.slots.iter().filter(|slot| !slot.is_empty()).cloned().collect();
        self.slots.fill(ItemStack::air());
        for slot in 0..self.slots.len() {
            self.set_stack_id(slot, 0);
        }
        taken
    }

    pub fn take_range(&mut self, range: Range<usize>) -> Vec<ItemStack> {
        let end = range.end.min(self.slots.len());
        let mut removed = Vec::new();
        for slot in range.start.min(end)..end {
            if !self.slots[slot].is_empty() {
                removed.push(std::mem::replace(&mut self.slots[slot], ItemStack::air()));
            }
            self.set_stack_id(slot, 0);
        }
        removed
    }

    pub fn take_where(&mut self, mut taken: impl FnMut(&ItemStack) -> bool) -> Vec<ItemStack> {
        let mut removed = Vec::new();
        for slot in 0..self.slots.len() {
            if !self.slots[slot].is_empty() && taken(&self.slots[slot]) {
                removed.push(std::mem::replace(&mut self.slots[slot], ItemStack::air()));
                self.set_stack_id(slot, 0);
            }
        }
        removed
    }

    pub fn swap(&mut self, from: usize, to: usize) -> bool {
        if from >= self.slots.len() || to >= self.slots.len() {
            return false;
        }

        self.slots.swap(from, to);
        self.renew(from);
        self.renew(to);
        true
    }
}

pub const ENDER_CHEST_SIZE: usize = 27;

#[derive(Component, Clone)]
pub struct EnderChest(pub Inventory);

impl EnderChest {
    pub fn new() -> Self {
        Self(Inventory::new(ENDER_CHEST_SIZE))
    }
}

impl Default for EnderChest {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Component, Clone)]
pub struct PlayerInventory {
    main: Inventory,
    offhand: Inventory,
    armor: Inventory,
    ui: Inventory,

    held_slot: u8,
    held_slot_dirty: bool,
    requested: Vec<RequestedSlot>,
}

#[derive(Clone, Copy)]
struct RequestedSlot {
    request_id: i32,
    address: SlotAddress,
    stack_id: i32,
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerInventory {
    pub fn new() -> Self {
        Self {
            main: Inventory::new(MAIN_SIZE),
            offhand: Inventory::new(OFFHAND_SIZE),
            armor: Inventory::new(ARMOR_SIZE),
            ui: Inventory::new(UI_SIZE),

            held_slot: 0,
            held_slot_dirty: false,
            requested: Vec::new(),
        }
    }

    pub fn remember_request(&mut self, request_id: i32, slots: impl IntoIterator<Item = (SlotAddress, i32)>) {
        for (address, stack_id) in slots {
            self.requested.retain(|known| known.address != address);
            self.requested.push(RequestedSlot { request_id, address, stack_id });
        }
        let excess = self.requested.len().saturating_sub(REMEMBERED_REQUEST_SLOTS);
        self.requested.drain(..excess);
    }

    pub fn requested_stack_id(&self, request_id: i32, address: SlotAddress) -> Option<i32> {
        self.requested
            .iter()
            .find(|known| known.request_id == request_id && known.address == address)
            .map(|known| known.stack_id)
    }

    pub fn main(&self) -> &Inventory {
        &self.main
    }

    pub fn main_mut(&mut self) -> &mut Inventory {
        &mut self.main
    }

    pub fn offhand(&self) -> &Inventory {
        &self.offhand
    }

    pub fn offhand_mut(&mut self) -> &mut Inventory {
        &mut self.offhand
    }

    pub fn armor(&self) -> &Inventory {
        &self.armor
    }

    pub fn armor_mut(&mut self) -> &mut Inventory {
        &mut self.armor
    }

    pub fn ui(&self) -> &Inventory {
        &self.ui
    }

    pub fn ui_mut(&mut self) -> &mut Inventory {
        &mut self.ui
    }

    pub fn crafting_grid(&self, large: bool) -> [ItemStack; GRID_SIZE] {
        std::array::from_fn(|cell| {
            if !recipe::in_grid(cell, large) {
                return ItemStack::air();
            }
            self.ui.get(recipe::client_slot(cell, large)).cloned().unwrap_or_else(ItemStack::air)
        })
    }

    pub fn take_all(&mut self) -> Vec<ItemStack> {
        [&mut self.main, &mut self.armor, &mut self.offhand, &mut self.ui].into_iter().flat_map(Inventory::take_all).collect()
    }

    pub fn take_death_drops(&mut self) -> Vec<ItemStack> {
        let dropped = |stack: &ItemStack| !stack.data.as_ref().is_some_and(|data| data.keep_on_death);
        [&mut self.main, &mut self.armor, &mut self.offhand, &mut self.ui]
            .into_iter()
            .flat_map(|inventory| inventory.take_where(dropped))
            .collect()
    }

    pub fn held_slot(&self) -> u8 {
        self.held_slot
    }

    pub fn set_held_slot(&mut self, slot: u8) -> bool {
        if slot as usize >= HOTBAR_SIZE {
            return false;
        }

        if self.held_slot != slot {
            self.held_slot = slot;
            self.held_slot_dirty = true;
        }
        true
    }

    pub fn is_held_slot_dirty(&self) -> bool {
        self.held_slot_dirty
    }

    pub fn is_dirty(&self) -> bool {
        self.held_slot_dirty || [&self.main, &self.offhand, &self.armor, &self.ui].into_iter().any(Inventory::is_dirty)
    }

    pub fn clean(&mut self) {
        self.held_slot_dirty = false;
        for inventory in [&mut self.main, &mut self.offhand, &mut self.armor, &mut self.ui] {
            inventory.clean();
        }
    }

    pub fn clean_held_slot(&mut self) {
        self.held_slot_dirty = false;
    }

    pub fn acknowledge(&mut self, address: SlotAddress, stack_id: i32) {
        let container = match address.container {
            Container::Main => &mut self.main,
            Container::Offhand => &mut self.offhand,
            Container::Armor => &mut self.armor,
            Container::Ui => &mut self.ui,
            _ => return,
        };
        if container.stack_id(address.slot) == stack_id {
            container.clean_slot(address.slot);
        }
    }

    pub fn held_item(&self) -> &ItemStack {
        self.main.get(self.held_slot as usize).unwrap_or(const { &ItemStack::air() })
    }

    /// Equips the item the player picked: an existing stack is moved into the hand, otherwise the
    /// item is put in the first free slot. `allow_new` is false for players with finite resources,
    /// they may only pick what they already carry. Returns whether anything changed.
    pub fn pick_item(&mut self, item: ItemStack, allow_new: bool) -> bool {
        if let Some(slot) = self.main.first(&item) {
            return if slot < HOTBAR_SIZE {
                self.set_held_slot(slot as u8)
            } else {
                self.main.swap(self.held_slot as usize, slot)
            };
        }

        if !allow_new {
            return false;
        }

        match self.main.first_empty() {
            None => self.main.set(self.held_slot as usize, item),
            Some(slot) if slot < HOTBAR_SIZE => self.main.set(slot, item) && self.set_held_slot(slot as u8),
            Some(slot) => self.main.swap(self.held_slot as usize, slot) && self.main.set(self.held_slot as usize, item),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    #[test]
    fn add_stacks_only_identical_data_and_honours_the_max() {
        let mut inventory = Inventory::new(3);
        let mut worn = stack(1, 1);
        worn.edit_data(|data| data.damage = 5);
        assert!(inventory.add(worn.clone(), 1));
        assert!(inventory.add(worn.clone(), 1));
        assert!(inventory.add(stack(1, 1), 1));
        assert!(!inventory.add(worn, 1));
        assert!(inventory.slots().iter().all(|slot| slot.count == 1));

        let mut plain = Inventory::new(2);
        assert!(plain.add(stack(2, 40), 64));
        assert!(plain.add(stack(2, 40), 64));
        assert_eq!((plain.get(0).unwrap().count, plain.get(1).unwrap().count), (64, 16));
    }

    #[test]
    fn take_all_empties_every_container_and_returns_the_stacks() {
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, stack(1, 5));
        inventory.main_mut().set(20, stack(2, 64));
        inventory.armor_mut().set(1, stack(3, 1));
        inventory.offhand_mut().set(0, stack(4, 1));
        inventory.ui_mut().set(UI_CURSOR, stack(5, 2));
        inventory.ui_mut().set(UI_SMALL_GRID.start + 3, stack(6, 3));

        let mut taken = inventory.take_all();
        taken.sort_by_key(|stack| stack.id);
        assert_eq!(taken, vec![stack(1, 5), stack(2, 64), stack(3, 1), stack(4, 1), stack(5, 2), stack(6, 3)]);

        for container in [inventory.main(), inventory.armor(), inventory.offhand(), inventory.ui()] {
            assert!(container.slots().iter().all(ItemStack::is_empty));
            assert!((0..container.size()).all(|slot| container.stack_id(slot) == 0));
        }
        assert!(inventory.take_all().is_empty());
    }

    #[test]
    fn death_drops_include_the_ui_slots() {
        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(UI_CURSOR, stack(1, 2));
        inventory.ui_mut().set(UI_LARGE_GRID.start, stack(2, 3));
        let mut dropped = inventory.take_death_drops();
        dropped.sort_by_key(|stack| stack.id);
        assert_eq!(dropped, vec![stack(1, 2), stack(2, 3)]);
    }

    #[test]
    fn the_crafting_grid_adapters_follow_the_client_slot_mapping() {
        assert_eq!(recipe::client_slot(0, false), UI_SMALL_GRID.start);
        assert_eq!(recipe::client_slot(0, true), UI_LARGE_GRID.start);
        assert_eq!(UI_CRAFTING, UI_SMALL_GRID.start..UI_LARGE_GRID.end);
        const { assert!(UI_LARGE_GRID.end <= UI_SIZE) };

        let mut inventory = PlayerInventory::new();
        inventory.ui_mut().set(UI_SMALL_GRID.start + 1, stack(1, 1));
        inventory.ui_mut().set(UI_SMALL_GRID.start + 2, stack(2, 1));
        let small = inventory.crafting_grid(false);
        assert_eq!((small[1].id, small[3].id), (1, 2));
        assert_eq!(small.iter().filter(|stack| !stack.is_empty()).count(), 2);
        assert!(inventory.crafting_grid(true).iter().all(ItemStack::is_empty));

        inventory.ui_mut().set(UI_LARGE_GRID.start + 8, stack(3, 1));
        assert_eq!(inventory.crafting_grid(true)[8].id, 3);
    }

    #[test]
    fn items_kept_on_death_stay_in_their_slots() {
        let mut inventory = PlayerInventory::new();
        let mut kept = stack(1, 1);
        kept.edit_data(|data| data.keep_on_death = true);
        inventory.main_mut().set(3, kept.clone());
        inventory.main_mut().set(4, stack(2, 8));
        inventory.armor_mut().set(0, stack(3, 1));

        let mut dropped = inventory.take_death_drops();
        dropped.sort_by_key(|stack| stack.id);
        assert_eq!(dropped, vec![stack(2, 8), stack(3, 1)]);
        assert_eq!(inventory.main().get(3), Some(&kept));
        assert!(inventory.armor().slots().iter().all(ItemStack::is_empty));
    }
}
