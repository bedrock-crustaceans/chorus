use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    Living,
    Any,
    Count,
    Tens,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressurePlateComponent {
    pub level: &'static str,
    pub weighting: Weighting,
    pub recheck: i64,
    pub sounds: [&'static str; 2],
}

impl BlockComponent for PressurePlateComponent {}
