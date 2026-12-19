use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripwireComponent {
    pub powered: CowArc<'static, str>,
    pub reach: i32,
    pub recheck: i64,
}

impl BlockComponent for TripwireComponent {}
