use chorus_block::component::support_component::*;
use chorus_core::math::enums::block_face::BlockFace;

#[test]
fn a_face_holds_what_its_part_covers() {
    assert!(SupportFace::All.holds(SupportFace::Inner));
    assert!(SupportFace::All.holds(SupportFace::Outer));
    assert!(SupportFace::Inner.holds(SupportFace::Inner));
    assert!(!SupportFace::Inner.holds(SupportFace::Outer));
    assert!(SupportFace::Outer.holds(SupportFace::Outer));
    assert!(!SupportFace::Outer.holds(SupportFace::Inner));
    assert!(!SupportFace::Inner.holds(SupportFace::All));
}

#[test]
fn the_constants_carry_their_faces() {
    assert!(BlockFace::ALL.iter().all(|face| SupportComponent::ALL.face(*face) == Some(SupportFace::All)));
    assert!(BlockFace::ALL.iter().all(|face| SupportComponent::NONE.face(*face).is_none()));
    assert_eq!(SupportComponent::TOP.face(BlockFace::Up), Some(SupportFace::All));
    assert_eq!(SupportComponent::TOP.face(BlockFace::Down), None);
    assert_eq!(SupportComponent::BOTTOM.face(BlockFace::Down), Some(SupportFace::All));
    assert!(SupportComponent::POST.holds(BlockFace::Up, SupportFace::Inner));
    assert!(!SupportComponent::POST.holds(BlockFace::Up, SupportFace::Outer));
    assert!(SupportComponent::NONE.with(BlockFace::Up, SupportFace::Outer).holds(BlockFace::Up, SupportFace::Outer));
}

#[test]
fn snow_settles_on_leaves_and_on_tops_whose_inner_part_holds_but_not_on_walls_or_fences() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::component::placement_filter_component::{PlacementFace, PlacementFilterComponent};
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::supports;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let snow = registry.get_block_id(block_id::SNOW_LAYER).unwrap();
    let filter = registry.component::<PlacementFilterComponent>(snow).unwrap().clone();
    let holds = |identifier: &str, states: &[(&str, BlockState)]| {
        let support = registry.get_block_id_with_states(identifier, states).unwrap();
        supports(&registry, &filter, block_id::SNOW_LAYER, PlacementFace::Up, support)
    };
    assert!(holds(block_id::GRASS_BLOCK, &[]));
    assert!(holds(block_id::PACKED_ICE, &[]));
    assert!(holds(block_id::HONEY_BLOCK, &[]));
    assert!(holds(block_id::OAK_LEAVES, &[]));
    assert!(holds(block_id::OAK_SLAB, &[("minecraft:vertical_half", BlockState::Enum("top".into()))]));
    assert!(!holds(block_id::OAK_SLAB, &[("minecraft:vertical_half", BlockState::Enum("bottom".into()))]));
    assert!(holds(block_id::OAK_STAIRS, &[("upside_down_bit", BlockState::Bool(true))]));
    assert!(!holds(block_id::OAK_STAIRS, &[("upside_down_bit", BlockState::Bool(false))]));
    assert!(!holds(block_id::OAK_FENCE, &[]));
    assert!(!holds(block_id::GRASS_PATH, &[]));
    assert!(!holds(block_id::FARMLAND, &[]));
    assert!(!holds(block_id::ICE, &[]));
    assert!(!holds(block_id::BARRIER, &[]));
    assert!(holds(block_id::SNOW_LAYER, &[("height", BlockState::Int(7))]));
    assert!(!holds(block_id::SNOW_LAYER, &[("height", BlockState::Int(3))]));
    assert!(holds(block_id::SPRUCE_LEAVES, &[]));
    assert!(!holds(block_id::ANDESITE_WALL, &[]));
    assert!(!holds(block_id::CAULDRON, &[]));
}

#[test]
fn a_vine_keeps_the_faces_that_cling_or_hang_from_the_vine_above() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::{held_faces, is_supported};
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::IVec3;
    use std::collections::HashMap;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let vine = |bits: i32| registry.get_block_id_with_states(block_id::VINE, &[("vine_direction_bits", BlockState::Int(bits))]).unwrap();
    let air = registry.air();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let leaves = registry.get_block_id(block_id::OAK_LEAVES).unwrap();
    let honey = registry.get_block_id(block_id::HONEY_BLOCK).unwrap();
    let south = IVec3::new(0, 0, 1);
    let north = IVec3::new(0, 0, -1);
    let world = |cells: &[(IVec3, chorus_block::BlockId)]| cells.iter().copied().collect::<HashMap<_, _>>();
    let held = |cells: &HashMap<IVec3, chorus_block::BlockId>, block| held_faces(&registry, block, IVec3::ZERO, |at| Some(cells.get(&at).copied().unwrap_or(air)));

    assert_eq!(held(&world(&[(south, stone)]), vine(1)), Some(1));
    assert_eq!(held(&world(&[(south, leaves)]), vine(1)), Some(1));
    assert_eq!(held(&world(&[(south, honey)]), vine(1)), Some(0));
    assert_eq!(held(&world(&[(south, stone)]), vine(5)), Some(1));
    assert_eq!(held(&world(&[(north, stone), (IVec3::Y, vine(1))]), vine(5)), Some(5));
    assert_eq!(held(&world(&[(IVec3::Y, vine(4))]), vine(1)), Some(0));
    assert!(!is_supported(&registry, vine(1), IVec3::ZERO, |at| Some(world(&[]).get(&at).copied().unwrap_or(air))));
    assert!(is_supported(&registry, vine(1), IVec3::ZERO, |at| Some(world(&[(IVec3::Y, vine(3))]).get(&at).copied().unwrap_or(air))));
}
