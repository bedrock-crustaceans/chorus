use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct PickItemComponent {
    pub item: CowArc<'static, str>,
}

impl PickItemComponent {
    pub const fn new(item: &'static str) -> Self {
        Self { item: CowArc::Static(item) }
    }
}

impl BlockComponent for PickItemComponent {}
