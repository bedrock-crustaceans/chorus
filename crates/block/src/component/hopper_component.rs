use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HopperComponent {
    pub locked: &'static str,
    pub cooldown: i32,
}

impl BlockComponent for HopperComponent {}
