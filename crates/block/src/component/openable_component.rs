use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenableComponent {
    pub open: &'static str,
    pub halves: Option<&'static str>,
    pub sounds: [&'static str; 2],
}

impl BlockComponent for OpenableComponent {}
