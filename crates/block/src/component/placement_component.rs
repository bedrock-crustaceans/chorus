use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementOrientation {
    Cardinal,
    PitchFacing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementComponent {
    pub orientation: PlacementOrientation,
}

impl BlockComponent for PlacementComponent {}
