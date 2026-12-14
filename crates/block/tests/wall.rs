use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::shape::resolve;
use chorus_block::state::block_state::BlockState;
use chorus_vanilla_data::DEFINITIONS;
use glam::IVec3;

const WALL: &str = "minecraft:cobblestone_wall";

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

fn resolved_run(registry: &BlockRegistry, above: &str) -> BlockId {
    let wall = registry.get_block_id(WALL).unwrap();
    let above = registry.get_block_id(above).unwrap();
    let block_at = |position: IVec3| match position {
        IVec3 { x: -1 | 1, y: 0, z: 0 } => Some(wall),
        IVec3 { x: 0, y: 1, z: 0 } => Some(above),
        _ => Some(registry.air()),
    };
    resolve(registry, wall, IVec3::ZERO, block_at)
}

fn state(registry: &BlockRegistry, block: BlockId, name: &str) -> BlockState {
    registry.get_permutation(block).unwrap().get_state_value(name).unwrap().clone()
}

#[test]
fn a_straight_run_under_air_has_no_post() {
    let registry = registry();
    let wall = resolved_run(&registry, "minecraft:air");
    assert_eq!(state(&registry, wall, "wall_post_bit"), BlockState::Bool(false));
}

#[test]
fn a_torch_above_a_straight_run_brings_the_post_back() {
    let registry = registry();
    let wall = resolved_run(&registry, "minecraft:torch");
    assert_eq!(state(&registry, wall, "wall_post_bit"), BlockState::Bool(true));
    assert_eq!(state(&registry, wall, "wall_connection_type_east"), BlockState::from("short"));
}

#[test]
fn a_flower_above_a_straight_run_brings_the_post_back() {
    let registry = registry();
    let wall = resolved_run(&registry, "minecraft:poppy");
    assert_eq!(state(&registry, wall, "wall_post_bit"), BlockState::Bool(true));
}

#[test]
fn a_full_block_above_a_straight_run_makes_the_arms_tall() {
    let registry = registry();
    let wall = resolved_run(&registry, "minecraft:stone");
    assert_eq!(state(&registry, wall, "wall_connection_type_east"), BlockState::from("tall"));
    assert_eq!(state(&registry, wall, "wall_connection_type_west"), BlockState::from("tall"));
}
