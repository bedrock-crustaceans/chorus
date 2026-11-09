use crate::component::block_component::BlockComponent;

#[derive(Clone, Debug)]
pub struct LightDampeningComponent {
    pub dampening: i32,
}

pub const DEFAULT_LIGHT_DAMPENING: i32 = 15;

impl BlockComponent for LightDampeningComponent {}
