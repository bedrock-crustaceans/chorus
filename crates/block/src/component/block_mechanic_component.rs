use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMechanic {
    Falling,
    SupportedPlant,
    GrassSpread { bare: &'static str },
    Bed,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockMechanicComponent {
    pub mechanic: BlockMechanic,
}

impl BlockMechanicComponent {
    pub const fn new(mechanic: BlockMechanic) -> Self {
        Self { mechanic }
    }
}

impl BlockComponent for BlockMechanicComponent {}
