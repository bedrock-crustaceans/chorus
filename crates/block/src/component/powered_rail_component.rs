use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoweredRailComponent {
    pub powered: CowArc<'static, str>,
    pub direction: CowArc<'static, str>,
    pub reach: u32,
}

impl BlockComponent for PoweredRailComponent {}
