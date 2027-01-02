use crate::component::block_component::BlockComponent;
use crate::component::support_component::SupportKind;
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;

pub const DRAPE_NONE: &str = "none";
pub const DRAPE_SHORT: &str = "short";
pub const DRAPE_TALL: &str = "tall";

#[derive(Clone, Debug)]
pub struct DrapeComponent {
    pub sides: CowArc<'static, [(CowArc<'static, str>, BlockFace)]>,
    pub upper: CowArc<'static, str>,
    pub clings_to: SupportKind,
}

impl DrapeComponent {
    pub const fn new(sides: &'static [(CowArc<'static, str>, BlockFace)], upper: &'static str, clings_to: SupportKind) -> Self {
        Self {
            sides: CowArc::Static(sides),
            upper: CowArc::Static(upper),
            clings_to,
        }
    }
}

impl BlockComponent for DrapeComponent {}
