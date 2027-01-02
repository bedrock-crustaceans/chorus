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
    ClickedFaceOrSpan,
    ClickedFaceOrAgainstItself,
    ClickedFaceExceptDown,
    ClickedHalf,
    ClickedSide,
    ClickedSideOrAnySupportedSide,
    ClickedSideOrTowardPlayer,
    TowardClicked,
    TowardClickedSide,
    TowardClickedAlongPlayer,
    TowardClickedSideOrDown,
    TowardClickedOrSupported,
    TowardPlayer(Tilt),
    AwayFromPlayer,
    AlongPlayer,
    LeftOfPlayer,
    SpunWithPlayer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub orientation: Orientation,
    pub facing: Facing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementComponent {
    pub turn: Turn,
    pub second: Option<Turn>,
    pub needs_empty_cell: bool,
}

impl PlacementComponent {
    pub const fn new(orientation: Orientation, facing: Facing) -> Self {
        Self {
            turn: Turn { orientation, facing },
            second: None,
            needs_empty_cell: false,
        }
    }

    pub const fn pair(first: Turn, second: Turn) -> Self {
        Self {
            turn: first,
            second: Some(second),
            needs_empty_cell: false,
        }
    }

    pub const fn into_empty_cell(mut self) -> Self {
        self.needs_empty_cell = true;
        self
    }
}

impl BlockComponent for PlacementComponent {}
