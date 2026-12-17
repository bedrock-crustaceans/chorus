use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeverComponent {
    pub sounds: [&'static str; 2],
}

impl BlockComponent for LeverComponent {}
