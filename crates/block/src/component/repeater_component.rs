use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepeaterComponent {
    pub delay: CowArc<'static, str>,
    pub delays: i32,
}

impl BlockComponent for RepeaterComponent {}
