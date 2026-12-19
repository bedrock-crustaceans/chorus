use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripwireHookComponent {
    pub attached: CowArc<'static, str>,
    pub powered: CowArc<'static, str>,
    pub reach: i32,
}

impl BlockComponent for TripwireHookComponent {}
