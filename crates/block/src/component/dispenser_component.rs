use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispenserComponent {
    pub triggered: &'static str,
    pub delay: i64,
    pub dropper: bool,
}

impl BlockComponent for DispenserComponent {}
