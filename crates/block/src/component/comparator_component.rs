use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparatorComponent {
    pub subtract: CowArc<'static, str>,
}

impl BlockComponent for ComparatorComponent {}
