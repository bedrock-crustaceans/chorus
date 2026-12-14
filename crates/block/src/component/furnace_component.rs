use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FurnaceType {
    Furnace,
    Blast,
    Smoker,
}

#[derive(Clone, Debug)]
pub struct FurnaceComponent {
    pub kind: FurnaceType,
    pub lit: bool,
    pub unlit_block: CowArc<'static, str>,
    pub lit_block: CowArc<'static, str>,
}

impl FurnaceComponent {
    pub const fn new(kind: FurnaceType, lit: bool, unlit_block: &'static str, lit_block: &'static str) -> Self {
        Self {
            kind,
            lit,
            unlit_block: CowArc::Static(unlit_block),
            lit_block: CowArc::Static(lit_block),
        }
    }

    pub fn identifier(&self, lit: bool) -> &str {
        if lit { &self.lit_block } else { &self.unlit_block }
    }
}

impl BlockComponent for FurnaceComponent {}
