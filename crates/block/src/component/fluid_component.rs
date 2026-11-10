use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidType {
    Water,
    Lava,
}

#[derive(Clone, Copy, Debug)]
pub struct FluidComponent {
    pub kind: FluidType,
}

impl BlockComponent for FluidComponent {}
