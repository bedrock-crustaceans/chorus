use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExperienceDropComponent {
    pub min: i32,
    pub max: i32,
}

impl BlockComponent for ExperienceDropComponent {}
