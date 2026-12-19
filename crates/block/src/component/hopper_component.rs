use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HopperComponent {
    pub locked: CowArc<'static, str>,
    pub cooldown: i32,
}

impl BlockComponent for HopperComponent {}
