use crate::component::block_component::BlockComponent;
use crate::component::window_component::WindowKind;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct FurnaceComponent {
    pub cook_ticks: i16,
    pub smelts: CowArc<'static, [CowArc<'static, str>]>,
    pub window: WindowKind,
    pub lit: bool,
    pub unlit_block: CowArc<'static, str>,
    pub lit_block: CowArc<'static, str>,
}

impl FurnaceComponent {
    pub const fn new(cook_ticks: i16, smelts: &'static [CowArc<'static, str>], window: WindowKind, lit: bool, unlit_block: &'static str, lit_block: &'static str) -> Self {
        Self {
            cook_ticks,
            smelts: CowArc::Static(smelts),
            window,
            lit,
            unlit_block: CowArc::Static(unlit_block),
            lit_block: CowArc::Static(lit_block),
        }
    }

    pub fn smelts_group(&self, group: &str) -> bool {
        self.smelts.iter().any(|smelted| smelted.as_ref() == group)
    }

    pub fn identifier(&self, lit: bool) -> &str {
        if lit { &self.lit_block } else { &self.unlit_block }
    }
}

impl BlockComponent for FurnaceComponent {}
