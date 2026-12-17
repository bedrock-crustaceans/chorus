use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoweredRailComponent {
    pub powered: &'static str,
    pub direction: &'static str,
    pub reach: u32,
}

impl BlockComponent for PoweredRailComponent {}
