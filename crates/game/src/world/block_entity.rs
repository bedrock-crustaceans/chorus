use crate::level::DimensionId;
use glam::IVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockEntityKey {
    pub dimension: DimensionId,
    pub position: IVec3,
}

impl BlockEntityKey {
    pub const fn new(dimension: DimensionId, position: IVec3) -> Self {
        Self { dimension, position }
    }
}
