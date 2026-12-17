use super::reaction::SignalDispatch;
use super::signal::SignalTable;
use crate::block::BlockId;
use crate::block::block_permutation::BlockPermutation;
use crate::block::state::block_state::BlockState;
use crate::registry::block_registry::{BlockRegistry, PermutationTable};
use bevy_ecs::prelude::{Res, ResMut, Resource};
use std::sync::Arc;

#[derive(Resource, Default)]
pub struct RedstoneBlocks {
    permutations: Arc<PermutationTable>,
    air: BlockId,
    signals: SignalTable,
}

impl RedstoneBlocks {
    pub fn from_registry(registry: &BlockRegistry, dispatch: &SignalDispatch) -> Self {
        Self {
            permutations: registry.permutation_table(),
            air: registry.get_block_id(chorus_vanilla_data::block_id::AIR).unwrap_or_default(),
            signals: SignalTable::from_registry(registry, dispatch),
        }
    }

    pub fn refresh(registry: Res<BlockRegistry>, dispatch: Res<SignalDispatch>, mut blocks: ResMut<RedstoneBlocks>) {
        *blocks = Self::from_registry(&registry, &dispatch);
    }

    pub fn flag(&self, block_id: BlockId, name: &str) -> Option<bool> {
        match self.permutations.get(&block_id.0)?.get_state_value(name)? {
            BlockState::Bool(value) => Some(*value),
            BlockState::Int(value) => Some(*value != 0),
            BlockState::Enum(_) => None,
        }
    }

    pub fn number(&self, block_id: BlockId, name: &str) -> Option<i32> {
        match self.permutations.get(&block_id.0)?.get_state_value(name)? {
            BlockState::Int(value) => Some(*value),
            BlockState::Bool(value) => Some(*value as i32),
            BlockState::Enum(_) => None,
        }
    }

    pub fn block_nbt(&self, block_id: BlockId) -> Option<nbtx::Value> {
        self.permutations.get(&block_id.0).map(BlockPermutation::to_nbt)
    }

    pub fn signals(&self) -> &SignalTable {
        &self.signals
    }

    pub fn air(&self) -> BlockId {
        self.air
    }

    pub fn is_conductor(&self, block_id: BlockId) -> bool {
        self.signals.get(block_id).conducts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::math::enums::block_face::BlockFace;
    use chorus_vanilla_data::block_id;

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn plain_solid_blocks_conduct_and_glass_or_slabs_do_not() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry, &crate::tests::vanilla_dispatch());
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        assert!(table.is_conductor(id(block_id::STONE)));
        assert!(table.is_conductor(id(block_id::DIRT)));
        assert!(!table.is_conductor(id(block_id::AIR)));
        assert!(!table.is_conductor(id(block_id::REDSTONE_WIRE)));
        assert!(!table.is_conductor(id(block_id::GLASS)));
    }

    #[test]
    fn signal_blocks_are_recognised_by_identifier() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry, &crate::tests::vanilla_dispatch());
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        for identifier in [block_id::REDSTONE_BLOCK, block_id::LEVER, block_id::STONE_BUTTON, block_id::UNPOWERED_REPEATER] {
            assert!(table.signals().find(id(identifier)).is_some(), "{identifier}");
        }
        assert!(table.signals().find(id(block_id::STONE)).is_none());
    }

    #[test]
    fn a_torch_in_its_default_state_stands_and_lights_to_the_written_variant() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry, &crate::tests::vanilla_dispatch());
        let signals = table.signals();
        let torch = registry.get_block_id(block_id::REDSTONE_TORCH).unwrap();
        assert_eq!(signals.get(torch).facing, Some(BlockFace::Down));
        let unlit = signals.with_active(torch, false).unwrap();
        let relit = signals.with_active(unlit, true).unwrap();
        assert_ne!(relit, torch);
        assert_eq!(signals.get(relit).facing, Some(BlockFace::Down));
        assert!(signals.get(relit).active);
    }
}
