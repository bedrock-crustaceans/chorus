use atomicow::CowArc;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::connection_component::{ConnectionComponent, ConnectionId};
use chorus_block::connection::{ConnectionContext, SIDE_STATES, derive_side_flags};
use chorus_block::shape::resolve;
use chorus_block::state::block_state::BlockState;
use chorus_vanilla_data::DEFINITIONS;
use glam::IVec3;

const FENCE: &str = "minecraft:oak_fence";

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

fn sides(registry: &BlockRegistry, block: BlockId) -> Vec<BlockState> {
    let permutation = registry.get_permutation(block).unwrap();
    SIDE_STATES.iter().map(|(_, name)| permutation.get_state_value(name).unwrap().clone()).collect()
}

fn surrounded(registry: &BlockRegistry, fence: BlockId) -> BlockId {
    let stone = registry.get_block_id("minecraft:stone").unwrap();
    resolve(registry, fence, IVec3::ZERO, |position| Some(if position.y == 0 { stone } else { registry.air() }))
}

fn invert(context: &ConnectionContext) -> Option<Vec<(CowArc<'static, str>, BlockState)>> {
    let mut states = derive_side_flags(context)?;
    for (_, value) in &mut states {
        *value = BlockState::Bool(*value != BlockState::Bool(true));
    }
    Some(states)
}

#[test]
fn a_kind_derives_its_blocks_with_the_function_on_its_component() {
    let mut registry = registry();
    let fence = registry.get_block_id(FENCE).unwrap();
    assert_eq!(sides(&registry, surrounded(&registry, fence)), vec![BlockState::Bool(true); 4]);

    let custom = ConnectionId(CowArc::Static("custom_kind"));
    registry.insert_component(FENCE, ConnectionComponent::new(custom, true, invert));
    assert_eq!(sides(&registry, surrounded(&registry, fence)), vec![BlockState::Bool(false); 4]);
}
