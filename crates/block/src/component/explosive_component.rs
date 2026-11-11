use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosiveComponent {
    pub radius: f32,
    pub fuse: u32,
}

impl BlockComponent for ExplosiveComponent {}
