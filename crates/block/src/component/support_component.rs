use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportFaces {
    None,
    Top,
    All,
}

#[derive(Clone, Debug)]
pub struct SupportComponent {
    pub faces: SupportFaces,
}

impl BlockComponent for SupportComponent {}

impl SupportComponent {
    pub const TOP: Self = Self { faces: SupportFaces::Top };
    pub const ALL: Self = Self { faces: SupportFaces::All };
}
