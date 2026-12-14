use crate::component::block_component::BlockComponent;

#[derive(Clone, Debug)]
pub struct PickableComponent {
    pub pickable: bool,
}

impl PickableComponent {
    pub const NEVER: Self = Self { pickable: false };
}

impl BlockComponent for PickableComponent {}
