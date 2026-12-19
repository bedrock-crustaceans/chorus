use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaylightDetectorComponent {
    pub inverted: bool,
    pub level: CowArc<'static, str>,
    pub interval: i64,
}

impl BlockComponent for DaylightDetectorComponent {}
