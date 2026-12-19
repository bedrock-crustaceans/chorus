use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DispenserComponent {
    pub triggered: CowArc<'static, str>,
    pub delay: i64,
    pub dropper: bool,
}

impl BlockComponent for DispenserComponent {}
