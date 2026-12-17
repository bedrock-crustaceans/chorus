use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LampComponent {
    pub off_delay: i64,
}

impl BlockComponent for LampComponent {}
