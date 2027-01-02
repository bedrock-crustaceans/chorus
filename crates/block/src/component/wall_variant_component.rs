use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallVariantComponent {
    pub block: CowArc<'static, str>,
}

impl WallVariantComponent {
    pub const fn new(block: &'static str) -> Self {
        Self { block: CowArc::Static(block) }
    }
}

impl BlockComponent for WallVariantComponent {}
