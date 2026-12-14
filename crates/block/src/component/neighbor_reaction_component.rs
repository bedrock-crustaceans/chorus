use crate::component::block_component::BlockComponent;

pub const FALL_WHEN_UNSUPPORTED: &str = "fall_when_unsupported";

pub const BREAK_WHEN_UNSUPPORTED: &str = "break_when_unsupported";

pub const TRIM_WHEN_UNSUPPORTED: &str = "trim_when_unsupported";

#[derive(Clone, Copy, Debug)]
pub struct NeighborReactionComponent {
    pub reactions: &'static [&'static str],
}

impl NeighborReactionComponent {
    pub const fn new(reactions: &'static [&'static str]) -> Self {
        Self { reactions }
    }
}

impl BlockComponent for NeighborReactionComponent {}
