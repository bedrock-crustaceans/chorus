use super::slots::{ARMOR_SIZE, Inventory, MAIN_SIZE, OFFHAND_SIZE, PlayerInventory, UI_CURSOR};
use super::stack_request::{Container, SlotAddress};
use bevy_ecs::prelude::Component;

#[derive(Component, Clone, Debug)]
pub struct ShownInventory {
    main: Vec<i32>,
    offhand: Vec<i32>,
    armor: Vec<i32>,
    cursor: i32,
    held_slot: u8,
    deferred: bool,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct InventoryDiff {
    pub main: Vec<usize>,
    pub offhand: Vec<usize>,
    pub armor: Vec<usize>,
    pub cursor: bool,
    pub held_slot: bool,
}

impl InventoryDiff {
    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.offhand.is_empty() && self.armor.is_empty() && !self.cursor && !self.held_slot
    }
}

fn stack_ids(inventory: &Inventory) -> Vec<i32> {
    (0..inventory.size()).map(|slot| inventory.stack_id(slot)).collect()
}

fn changed_slots(shown: &[i32], inventory: &Inventory) -> Vec<usize> {
    (0..inventory.size()).filter(|slot| shown.get(*slot).copied() != Some(inventory.stack_id(*slot))).collect()
}

impl Default for ShownInventory {
    fn default() -> Self {
        Self::of(&PlayerInventory::new())
    }
}

impl ShownInventory {
    pub fn of(inventory: &PlayerInventory) -> Self {
        Self {
            main: stack_ids(inventory.main()),
            offhand: stack_ids(inventory.offhand()),
            armor: stack_ids(inventory.armor()),
            cursor: inventory.ui().stack_id(UI_CURSOR),
            held_slot: inventory.held_slot(),
            deferred: false,
        }
    }

    pub fn mark_all(&mut self, inventory: &PlayerInventory) {
        *self = Self::of(inventory);
    }

    pub fn mark_slot(&mut self, address: SlotAddress, stack_id: i32) {
        let shown = match address.container {
            Container::Main if address.slot < MAIN_SIZE => &mut self.main[address.slot],
            Container::Offhand if address.slot < OFFHAND_SIZE => &mut self.offhand[address.slot],
            Container::Armor if address.slot < ARMOR_SIZE => &mut self.armor[address.slot],
            Container::Ui if address.slot == UI_CURSOR => &mut self.cursor,
            _ => return,
        };
        *shown = stack_id;
    }

    pub fn mark_held_slot(&mut self, slot: u8) {
        self.held_slot = slot;
    }

    pub fn defer(&mut self) {
        self.deferred = true;
    }

    pub fn is_deferred(&self) -> bool {
        self.deferred
    }

    pub fn diff(&self, inventory: &PlayerInventory) -> InventoryDiff {
        InventoryDiff {
            main: changed_slots(&self.main, inventory.main()),
            offhand: changed_slots(&self.offhand, inventory.offhand()),
            armor: changed_slots(&self.armor, inventory.armor()),
            cursor: self.cursor != inventory.ui().stack_id(UI_CURSOR),
            held_slot: self.held_slot != inventory.held_slot(),
        }
    }
}
