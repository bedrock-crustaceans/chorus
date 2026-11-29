use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct PlacedByItemComponent {
    pub item: &'static str,
}

impl BlockComponent for PlacedByItemComponent {}
