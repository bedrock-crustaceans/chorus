use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tilt {
    Flat,
    Pitch,
    Height,
    InvertedHeight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    ClickedFace,
    ClickedSide,
    ClickedSideOrAnySupportedSide,
    TowardClicked,
    TowardClickedSide,
    TowardClickedAlongPlayer,
    TowardClickedSideOrDown,
    TowardClickedOrSupported,
    TowardPlayer(Tilt),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementComponent {
    pub orientation: Orientation,
    pub facing: Facing,
    pub needs_empty_cell: bool,
}

impl PlacementComponent {
    pub const fn new(orientation: Orientation, facing: Facing) -> Self {
        Self {
            orientation,
            facing,
            needs_empty_cell: false,
        }
    }

    pub const fn into_empty_cell(mut self) -> Self {
        self.needs_empty_cell = true;
        self
    }
}

impl BlockComponent for PlacementComponent {}
