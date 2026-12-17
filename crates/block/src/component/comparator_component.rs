use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComparatorComponent {
    pub subtract: &'static str,
}

impl BlockComponent for ComparatorComponent {}
