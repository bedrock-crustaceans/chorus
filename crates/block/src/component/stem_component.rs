use crate::component::block_component::BlockComponent;
use crate::orientation::Orientation;
use crate::state::block_state::BlockState;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct StemComponent {
    pub facing: Orientation,
    pub stem: CowArc<'static, [(CowArc<'static, str>, BlockState)]>,
}

impl StemComponent {
    pub const fn new(facing: Orientation, stem: &'static [(CowArc<'static, str>, BlockState)]) -> Self {
        Self { facing, stem: CowArc::Static(stem) }
    }
}

impl BlockComponent for StemComponent {}
