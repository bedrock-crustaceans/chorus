use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaylightDetectorComponent {
    pub inverted: bool,
    pub level: &'static str,
    pub interval: i64,
}

impl BlockComponent for DaylightDetectorComponent {}
