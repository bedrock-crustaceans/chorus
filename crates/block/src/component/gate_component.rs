use crate::component::block_component::BlockComponent;
use crate::component::connection_component::ConnectionId;
use crate::orientation::Orientation;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct GateComponent {
    pub facing: Orientation,
    pub lowered: CowArc<'static, str>,
    pub beside: ConnectionId,
}

impl GateComponent {
    pub const fn new(facing: Orientation, lowered: &'static str, beside: ConnectionId) -> Self {
        Self {
            facing,
            lowered: CowArc::Static(lowered),
            beside,
        }
    }
}

impl BlockComponent for GateComponent {}
