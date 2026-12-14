use crate::component::block_component::BlockComponent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PorousComponent;

impl BlockComponent for PorousComponent {}
