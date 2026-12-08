use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowKind {
    Chest,
    Hopper,
    Dropper,
    Dispenser,
    Furnace,
    BlastFurnace,
    Smoker,
    Enchanting,
    Anvil,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningFeedback {
    Lid,
    OpenBit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowComponent {
    pub window: WindowKind,
    pub opening: Option<OpeningFeedback>,
}

impl BlockComponent for WindowComponent {}
