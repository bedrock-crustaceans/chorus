use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonComponent {
    pub duration: i64,
    pub sounds: [&'static str; 2],
}

impl BlockComponent for ButtonComponent {}
