use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wetness {
    Submerged,
    Touching,
    TouchingOrBuried,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dried {
    Block(CowArc<'static, str>),
    State(CowArc<'static, str>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DryingComponent {
    pub needs: Wetness,
    pub dried: Dried,
}

impl DryingComponent {
    pub const fn into_block(needs: Wetness, block: &'static str) -> Self {
        Self {
            needs,
            dried: Dried::Block(CowArc::Static(block)),
        }
    }

    pub const fn into_state(needs: Wetness, state: &'static str) -> Self {
        Self {
            needs,
            dried: Dried::State(CowArc::Static(state)),
        }
    }
}

impl BlockComponent for DryingComponent {}
