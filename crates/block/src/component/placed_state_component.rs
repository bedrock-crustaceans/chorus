use crate::component::block_component::BlockComponent;
use crate::state::block_state::BlockState;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedStateComponent {
    pub state: CowArc<'static, str>,
    pub value: BlockState,
}

impl PlacedStateComponent {
    pub const fn new(state: &'static str, value: BlockState) -> Self {
        Self { state: CowArc::Static(state), value }
    }
}

impl BlockComponent for PlacedStateComponent {}
