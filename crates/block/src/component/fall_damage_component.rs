use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct FallDamageComponent {
    pub multiplier: f32,
}

impl BlockComponent for FallDamageComponent {}
