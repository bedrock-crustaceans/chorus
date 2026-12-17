use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GravityComponent {
    pub delay: u64,
}

impl BlockComponent for GravityComponent {}
