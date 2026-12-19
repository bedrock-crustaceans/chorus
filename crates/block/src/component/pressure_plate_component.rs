use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    Living,
    Any,
    Count,
    Tens,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressurePlateComponent {
    pub level: CowArc<'static, str>,
    pub weighting: Weighting,
    pub recheck: i64,
    pub sounds: [CowArc<'static, str>; 2],
}

impl BlockComponent for PressurePlateComponent {}
