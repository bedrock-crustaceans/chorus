use crate::component::block_component::BlockComponent;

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
pub enum InventoryWindow {
    Chest,
    Hopper,
    Dropper,
    Dispenser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryOpening {
    Silent,
    Lid,
    OpenBit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryPlacement {
    Unchanged,
    Cardinal,
    PitchFacing,
}

const FURNACE_SLOTS: &[SlotAccess] = &[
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryComponent {
    pub slots: u8,
    pub access: &'static [SlotAccess],
    pub window: InventoryWindow,
    pub opening: InventoryOpening,
    pub placement: InventoryPlacement,
    pub pairs: bool,
    pub personal: bool,
}

impl InventoryComponent {
    const fn base(slots: u8) -> Self {
        Self {
            slots,
            access: &[],
            window: InventoryWindow::Chest,
            opening: InventoryOpening::Silent,
            placement: InventoryPlacement::Unchanged,
            pairs: false,
            personal: false,
        }
    }

    pub const fn chest() -> Self {
        Self {
            opening: InventoryOpening::Lid,
            placement: InventoryPlacement::Cardinal,
            pairs: true,
            ..Self::base(27)
        }
    }

    pub const fn ender_chest() -> Self {
        Self {
            opening: InventoryOpening::Lid,
            placement: InventoryPlacement::Cardinal,
            personal: true,
            ..Self::base(27)
        }
    }

    pub const fn barrel() -> Self {
        Self {
            opening: InventoryOpening::OpenBit,
            placement: InventoryPlacement::PitchFacing,
            ..Self::base(27)
        }
    }

    pub const fn hopper() -> Self {
        Self {
            window: InventoryWindow::Hopper,
            ..Self::base(5)
        }
    }

    pub const fn dropper() -> Self {
        Self {
            window: InventoryWindow::Dropper,
            ..Self::base(9)
        }
    }

    pub const fn dispenser() -> Self {
        Self {
            window: InventoryWindow::Dispenser,
            ..Self::base(9)
        }
    }

    pub const fn furnace() -> Self {
        Self {
            access: FURNACE_SLOTS,
            ..Self::base(3)
        }
    }

    pub const fn is_open_storage(&self) -> bool {
        self.access.is_empty()
    }
}

impl BlockComponent for InventoryComponent {}
