use crate::component::block_component::BlockComponent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RedstoneConductivityComponent {
    pub conductor: bool,
}

impl BlockComponent for RedstoneConductivityComponent {}
