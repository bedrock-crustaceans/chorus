use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeverComponent {
    pub sounds: [CowArc<'static, str>; 2],
}

impl BlockComponent for LeverComponent {}
