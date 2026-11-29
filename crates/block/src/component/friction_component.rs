use crate::component::block_component::BlockComponent;

#[derive(Clone, Debug)]
pub struct FrictionComponent {
    pub friction: f32,
}

impl FrictionComponent {
    pub const DEFAULT: f32 = 0.6;
}

impl BlockComponent for FrictionComponent {}
