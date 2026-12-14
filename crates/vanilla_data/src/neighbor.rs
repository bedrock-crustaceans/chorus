use atomicow::CowArc;
use chorus_block::component::neighbor_reaction_component::{BREAK_WHEN_UNSUPPORTED, FALL_WHEN_UNSUPPORTED, NeighborReactionComponent, TRIM_WHEN_UNSUPPORTED};

pub const BREAK_WITHOUT_PARTNER: &str = "break_without_partner";

pub const WAKE_FLUID: &str = "wake_fluid";

pub const UPDATE_SCAFFOLDING: &str = "update_scaffolding";

pub const FALLS: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(FALL_WHEN_UNSUPPORTED)]);
pub const TRIMS: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(TRIM_WHEN_UNSUPPORTED)]);
pub const NEEDS_SUPPORT: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(BREAK_WHEN_UNSUPPORTED)]);
pub const BED: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(BREAK_WITHOUT_PARTNER)]);
pub const FLUID: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(WAKE_FLUID)]);
pub const SCAFFOLDING: NeighborReactionComponent = NeighborReactionComponent::new(&[CowArc::Static(UPDATE_SCAFFOLDING)]);
