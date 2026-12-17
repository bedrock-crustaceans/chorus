use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HopperComponent {
    pub locked: &'static str,
    pub interval: i64,
}

impl BlockComponent for HopperComponent {}
