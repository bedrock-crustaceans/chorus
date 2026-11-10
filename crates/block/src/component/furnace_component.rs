use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FurnaceType {
    Furnace,
    Blast,
    Smoker,
}

#[derive(Clone, Copy, Debug)]
pub struct FurnaceComponent {
    pub kind: FurnaceType,
    pub lit: bool,
    pub unlit_block: &'static str,
    pub lit_block: &'static str,
}

impl FurnaceComponent {
    pub const fn identifier(&self, lit: bool) -> &'static str {
        if lit { self.lit_block } else { self.unlit_block }
    }
}

impl BlockComponent for FurnaceComponent {}
