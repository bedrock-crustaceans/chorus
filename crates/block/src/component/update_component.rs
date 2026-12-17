use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::block_component::BlockComponent;
use crate::tick::DimensionInfo;
use glam::IVec3;

pub struct UpdateContext<'a> {
    pub registry: &'a BlockRegistry,
    pub block: BlockId,
    pub position: IVec3,
    pub source: IVec3,
    pub dimension: &'a DimensionInfo,
}

#[derive(Clone, Copy, Debug)]
pub enum UpdateComponent {
    Instant,
    Delayed(u64),
    Dynamic(fn(&UpdateContext) -> u64),
}

impl BlockComponent for UpdateComponent {}

impl UpdateComponent {
    pub fn delay(&self, context: &UpdateContext) -> Option<u64> {
        match self {
            Self::Instant => None,
            Self::Delayed(delay) => Some(*delay),
            Self::Dynamic(delay) => Some(delay(context)),
        }
    }
}
