use crate::block::BlockId;
use crate::level::{BlockUpdated, DimensionAccess, DimensionAccessMut, DimensionId, Dimensions, DimensionsMut};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::world::behavior::BlockUpdates;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::SystemParam;

#[derive(SystemParam)]
pub struct WorldBlocks<'w, 's> {
    level: Dimensions<'w, 's>,
    registry: Res<'w, BlockRegistry>,
}

impl WorldBlocks<'_, '_> {
    pub fn get(&self, dimension: DimensionId, position: BlockPos) -> Option<BlockId> {
        self.level.get_block(dimension, position, 0)
    }

    pub fn name(&self, dimension: DimensionId, position: BlockPos) -> Option<&str> {
        self.get(dimension, position)
            .and_then(|block| self.registry.get_permutation(block))
            .map(|permutation| permutation.get_identifier())
    }

    pub fn id(&self, name: &str) -> Option<BlockId> {
        self.registry.get_block_id(name)
    }

    pub fn registry(&self) -> &BlockRegistry {
        &self.registry
    }
}

#[derive(SystemParam)]
pub struct WorldBlocksMut<'w, 's> {
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    updated: MessageWriter<'w, BlockUpdated>,
    updates: Option<ResMut<'w, BlockUpdates>>,
}

impl WorldBlocksMut<'_, '_> {
    pub fn get(&self, dimension: DimensionId, position: BlockPos) -> Option<BlockId> {
        self.level.get_block(dimension, position, 0)
    }

    pub fn name(&self, dimension: DimensionId, position: BlockPos) -> Option<&str> {
        self.get(dimension, position)
            .and_then(|block| self.registry.get_permutation(block))
            .map(|permutation| permutation.get_identifier())
    }

    pub fn id(&self, name: &str) -> Option<BlockId> {
        self.registry.get_block_id(name)
    }

    pub fn set(&mut self, dimension: DimensionId, position: BlockPos, block: BlockId) -> bool {
        let set = self.level.set_block(dimension, position, 0, block, &mut self.updated);
        if set && let Some(updates) = self.updates.as_deref_mut() {
            updates.notify(dimension, position.into());
        }
        set
    }

    pub fn set_named(&mut self, dimension: DimensionId, position: BlockPos, name: &str) -> bool {
        self.id(name).is_some_and(|block| self.set(dimension, position, block))
    }
}
