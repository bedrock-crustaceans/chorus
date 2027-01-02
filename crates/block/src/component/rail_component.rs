use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailComponent {
    pub direction: CowArc<'static, str>,
    pub curves: bool,
}

impl RailComponent {
    pub const fn new(direction: &'static str, curves: bool) -> Self {
        Self {
            direction: CowArc::Static(direction),
            curves,
        }
    }
}

impl BlockComponent for RailComponent {}
