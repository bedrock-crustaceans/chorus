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

impl InventoryComponent {
    pub const fn storage(slots: u8, sharing: InventorySharing) -> Self {
        Self { slots, access: &[], sharing }
    }
}

impl BlockComponent for InventoryComponent {}
