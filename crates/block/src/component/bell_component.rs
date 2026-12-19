use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BellComponent {
    pub state: CowArc<'static, str>,
    pub sound: CowArc<'static, str>,
}

impl BlockComponent for BellComponent {}
