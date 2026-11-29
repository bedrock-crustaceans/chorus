use crate::component::block_component::BlockComponent;

pub const CHEST_SLOTS: u8 = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRole {
    Smeltable,
    Fuel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertFrom {
    Above,
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAccess {
    Insert { from: InsertFrom, role: ItemRole },
    Extract,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventorySharing {
    Own,
    Paired,
    PerPlayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryComponent {
    pub slots: u8,
    pub access: &'static [SlotAccess],
    pub sharing: InventorySharing,
}

const FURNACE_ACCESS: &[SlotAccess] = &[
    SlotAccess::Insert {
        from: InsertFrom::Above,
        role: ItemRole::Smeltable,
    },
    SlotAccess::Insert {
        from: InsertFrom::Beside,
        role: ItemRole::Fuel,
    },
    SlotAccess::Extract,
];

pub const HOPPER_SLOTS: u8 = 5;
pub const DISPENSER_SLOTS: u8 = 9;

impl InventoryComponent {
    pub const fn storage(slots: u8, sharing: InventorySharing) -> Self {
        Self { slots, access: &[], sharing }
    }

    pub const fn furnace() -> Self {
        Self {
            slots: FURNACE_ACCESS.len() as u8,
            access: FURNACE_ACCESS,
            sharing: InventorySharing::Own,
        }
    }
}

impl BlockComponent for InventoryComponent {}
