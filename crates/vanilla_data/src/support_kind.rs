use chorus_block::component::support_component::{SupportFaces, SupportKind};

pub const CLING: SupportKind = SupportKind::new("chorus:cling");
pub const SETTLE: SupportKind = SupportKind::new("chorus:settle");
pub const MULTIFACE: SupportKind = SupportKind::new("chorus:multiface");
pub const BUILDABLE: SupportKind = SupportKind::refining("chorus:buildable", ONLY_CLING);
pub const ROOT: SupportKind = SupportKind::refining("chorus:root", ONLY_BUILDABLE);

const ONLY_CLING: &[SupportKind] = &[CLING];
const ONLY_BUILDABLE: &[SupportKind] = &[BUILDABLE];

pub const HOLDS_CLING: &[(SupportKind, SupportFaces)] = &[(CLING, SupportFaces::ALL)];
pub const LEAVES: &[(SupportKind, SupportFaces)] = &[(SETTLE, SupportFaces::ALL), (CLING, SupportFaces::ALL), (BUILDABLE, SupportFaces::NONE), (MULTIFACE, SupportFaces::ALL)];
pub const MULTIFACE_ON_TOP: &[(SupportKind, SupportFaces)] = &[(MULTIFACE, SupportFaces::TOP)];
pub const REFUSES_CLING: &[(SupportKind, SupportFaces)] = &[(CLING, SupportFaces::NONE)];
pub const REFUSES_SETTLE: &[(SupportKind, SupportFaces)] = &[(SETTLE, SupportFaces::NONE)];
pub const REFUSES_BUILDABLE: &[(SupportKind, SupportFaces)] = &[(BUILDABLE, SupportFaces::NONE)];
pub const REFUSES_SETTLE_AND_BUILDABLE: &[(SupportKind, SupportFaces)] = &[(SETTLE, SupportFaces::NONE), (BUILDABLE, SupportFaces::NONE)];
pub const BUILDABLE_BUT_REFUSES_CLING: &[(SupportKind, SupportFaces)] = &[(CLING, SupportFaces::NONE), (BUILDABLE, SupportFaces::ALL)];
pub const TOP_SLAB: &[(SupportKind, SupportFaces)] = &[(BUILDABLE, SupportFaces::NONE), (ROOT, SupportFaces::TOP)];
