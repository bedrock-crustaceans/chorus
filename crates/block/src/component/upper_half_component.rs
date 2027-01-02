use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpperHalfComponent {
    pub state: CowArc<'static, str>,
}

impl UpperHalfComponent {
    pub const fn new(state: &'static str) -> Self {
        Self { state: CowArc::Static(state) }
    }
}

impl BlockComponent for UpperHalfComponent {}
