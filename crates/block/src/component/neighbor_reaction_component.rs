use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

pub const FALL_WHEN_UNSUPPORTED: &str = "fall_when_unsupported";

pub const BREAK_WHEN_UNSUPPORTED: &str = "break_when_unsupported";

pub const TRIM_WHEN_UNSUPPORTED: &str = "trim_when_unsupported";

#[derive(Clone, Debug)]
pub struct NeighborReactionComponent {
    pub reactions: CowArc<'static, [CowArc<'static, str>]>,
}

impl NeighborReactionComponent {
    pub const fn new(reactions: &'static [CowArc<'static, str>]) -> Self {
        Self { reactions: CowArc::Static(reactions) }
    }
}

impl BlockComponent for NeighborReactionComponent {}
