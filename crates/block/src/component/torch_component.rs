use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TorchComponent {
    pub burnout: usize,
    pub window: i64,
    pub relight: i64,
}

impl BlockComponent for TorchComponent {}
