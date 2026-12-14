use chorus_block::component::support_component::SupportKind;

pub const CLING: SupportKind = SupportKind::new("chorus:cling");
pub const SETTLE: SupportKind = SupportKind::new("chorus:settle");

pub const ONLY_SETTLE: &[SupportKind] = &[SETTLE];
pub const ONLY_CLING: &[SupportKind] = &[CLING];
pub const SETTLE_AND_CLING: &[SupportKind] = &[SETTLE, CLING];
