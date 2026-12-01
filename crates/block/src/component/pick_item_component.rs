use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct PickItemComponent {
    pub item: &'static str,
}

impl BlockComponent for PickItemComponent {}
