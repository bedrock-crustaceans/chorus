use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpreadsOnto {
    pub bare: CowArc<'static, str>,
}

impl BlockComponent for SpreadsOnto {}
