use crate::component::block_component::BlockComponent;
use crate::component::liquid_detection_component::LiquidType;
use crate::component::support_component::{SupportFace, SupportKind};
use crate::orientation::Orientation;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Copy, Debug)]
pub enum At {
    Here,
    Face(BlockFace),
    Facing(Orientation),
    AwayFrom(Orientation),
    Attached,
}

impl At {
    pub const BELOW: Self = Self::Face(BlockFace::Down);
    pub const ABOVE: Self = Self::Face(BlockFace::Up);
}

#[derive(Clone, Debug)]
pub enum Rule {
    Always,
    Held {
        at: At,
        need: Option<SupportFace>,
        kind: Option<SupportKind>,
    },
    Named {
        at: At,
        blocks: &'static [&'static str],
    },
    Tagged {
        at: At,
        tags: &'static [&'static str],
    },
    Fluid {
        at: At,
        fluid: Option<LiquidType>,
    },
    Solid {
        at: At,
    },
    Empty {
        at: At,
    },
    Itself {
        at: At,
    },
    ItselfOnFace {
        at: At,
    },
    State {
        state: &'static BlockStateDefinition,
        value: BlockState,
    },
    Any(&'static [Rule]),
    All(&'static [Rule]),
    Not(&'static Rule),
    From {
        at: At,
        rule: &'static Rule,
    },
    AnySide(&'static Rule),
    EverySide(&'static Rule),
    OnFaces {
        bits: &'static BlockStateDefinition,
        faces: &'static [BlockFace],
        rule: &'static Rule,
    },
}

impl Rule {
    pub const fn held(at: At) -> Self {
        Self::Held { at, need: None, kind: None }
    }

    pub const fn needs(at: At, need: SupportFace) -> Self {
        Self::Held { at, need: Some(need), kind: None }
    }

    pub const fn needs_as(at: At, need: SupportFace, kind: SupportKind) -> Self {
        Self::Held {
            at,
            need: Some(need),
            kind: Some(kind),
        }
    }

    pub const fn on(blocks: &'static [&'static str]) -> Self {
        Self::Named { at: At::BELOW, blocks }
    }
}

#[derive(Clone, Debug)]
pub struct SurvivalComponent {
    pub rule: Rule,
}

impl BlockComponent for SurvivalComponent {}

impl SurvivalComponent {
    pub const fn new(rule: Rule) -> Self {
        Self { rule }
    }
}
