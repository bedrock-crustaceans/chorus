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
pub struct OpeningSounds {
    pub open: &'static str,
    pub close: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningFeedback {
    Lid(OpeningSounds),
    OpenBit(OpeningSounds),
}

impl OpeningFeedback {
    pub fn sounds(self) -> OpeningSounds {
        match self {
            Self::Lid(sounds) | Self::OpenBit(sounds) => sounds,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowComponent {
    pub window: WindowKind,
    pub opening: Option<OpeningFeedback>,
}

impl BlockComponent for WindowComponent {}
