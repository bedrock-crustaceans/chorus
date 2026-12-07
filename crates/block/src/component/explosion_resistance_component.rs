use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionResistanceComponent {
    pub resistance: f32,
}

impl BlockComponent for ExplosionResistanceComponent {}
