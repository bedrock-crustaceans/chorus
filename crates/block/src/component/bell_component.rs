use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BellComponent {
    pub state: &'static str,
    pub sound: &'static str,
}

impl BlockComponent for BellComponent {}
