use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct ClimbableComponent {
    pub climbable: bool,
}

impl BlockComponent for ClimbableComponent {}
