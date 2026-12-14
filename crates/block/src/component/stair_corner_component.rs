use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;
use atomicow::CowArc;

pub const CORNER_NONE: &str = "none";
pub const CORNER_INNER_LEFT: &str = "inner_left";
pub const CORNER_INNER_RIGHT: &str = "inner_right";
pub const CORNER_OUTER_LEFT: &str = "outer_left";
pub const CORNER_OUTER_RIGHT: &str = "outer_right";

#[derive(Clone, Debug)]
pub struct StairCornerComponent {
    pub facing: Orientation,
    pub flipped: CowArc<'static, str>,
    pub corner: CowArc<'static, str>,
}

impl StairCornerComponent {
    pub const fn new(facing: Orientation, flipped: &'static str, corner: &'static str) -> Self {
        Self {
            facing,
            flipped: CowArc::Static(flipped),
            corner: CowArc::Static(corner),
        }
    }
}

impl BlockComponent for StairCornerComponent {}
