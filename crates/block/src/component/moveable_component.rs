use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct MoveableComponent {
    pub movement: Movement,
    pub sticky: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Both,
    Push,
    Break,
    None,
}

impl BlockComponent for MoveableComponent {}
