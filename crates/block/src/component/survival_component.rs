use crate::component::block_component::BlockComponent;
use crate::component::liquid_detection_component::LiquidType;
use crate::component::support_component::{SupportFace, SupportKind};
use crate::orientation::Orientation;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Debug)]
pub enum At {
    Here,
    Face(BlockFace),
    Facing(Orientation),
    AwayFrom(Orientation),
    Attached,
    Beside(BlockFace),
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
        blocks: CowArc<'static, [CowArc<'static, str>]>,
        state: Option<(CowArc<'static, BlockStateDefinition>, BlockState)>,
    },
    Tagged {
        at: At,
        tags: CowArc<'static, [CowArc<'static, str>]>,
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
        state: CowArc<'static, BlockStateDefinition>,
        value: BlockState,
    },
    Any(CowArc<'static, [Rule]>),
    All(CowArc<'static, [Rule]>),
    Not(CowArc<'static, Rule>),
    From {
        at: At,
        rule: CowArc<'static, Rule>,
    },
    AnySide(CowArc<'static, Rule>),
    EverySide(CowArc<'static, Rule>),
    OnFaces {
        bits: CowArc<'static, BlockStateDefinition>,
        faces: CowArc<'static, [BlockFace]>,
        rule: CowArc<'static, Rule>,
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

    pub const fn on(blocks: &'static [CowArc<'static, str>]) -> Self {
        Self::named(At::BELOW, blocks)
    }

    pub const fn named(at: At, blocks: &'static [CowArc<'static, str>]) -> Self {
        Self::Named {
            at,
            blocks: CowArc::Static(blocks),
            state: None,
        }
    }

    pub const fn named_in(at: At, blocks: &'static [CowArc<'static, str>], state: &'static BlockStateDefinition, value: BlockState) -> Self {
        Self::Named {
            at,
            blocks: CowArc::Static(blocks),
            state: Some((CowArc::Static(state), value)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmet {
    Break,
    Trim,
    Keep,
}

#[derive(Clone, Debug)]
pub struct SurvivalComponent {
    pub rule: Rule,
    pub on_unmet: Unmet,
}

impl BlockComponent for SurvivalComponent {}

impl SurvivalComponent {
    pub const fn new(rule: Rule, on_unmet: Unmet) -> Self {
        Self { rule, on_unmet }
    }
}
