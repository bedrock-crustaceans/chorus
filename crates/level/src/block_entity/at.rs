use super::component::BlockEntityIndex;
use crate::DimensionId;
use crate::levels::DimensionIndex;
use bevy_ecs::prelude::{Entity, Query, Res, World};
use bevy_ecs::system::SystemParam;
use glam::IVec3;

#[derive(SystemParam)]
pub struct BlockEntityAt<'w, 's> {
    dimensions: Res<'w, DimensionIndex>,
    indexes: Query<'w, 's, &'static BlockEntityIndex>,
}

impl BlockEntityAt<'_, '_> {
    pub fn get(&self, dimension: DimensionId, pos: IVec3) -> Option<Entity> {
        self.indexes.get(self.dimensions.get(dimension)?).ok()?.get(pos)
    }
}

pub fn block_entity_at(world: &World, dimension: DimensionId, pos: IVec3) -> Option<Entity> {
    world.get::<BlockEntityIndex>(world.get_resource::<DimensionIndex>()?.get(dimension)?)?.get(pos)
}
