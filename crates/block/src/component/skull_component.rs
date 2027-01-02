use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkullComponent {
    pub kind: i8,
}

impl BlockComponent for SkullComponent {}
