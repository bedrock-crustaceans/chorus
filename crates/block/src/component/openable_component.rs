use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenableComponent {
    pub open: CowArc<'static, str>,
    pub halves: Option<CowArc<'static, str>>,
    pub sounds: [CowArc<'static, str>; 2],
}

impl BlockComponent for OpenableComponent {}
