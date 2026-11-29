use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct BounceComponent {
    pub bounciness: f32,
}

impl BlockComponent for BounceComponent {}
