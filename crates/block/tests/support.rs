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
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let snow = registry.get_block_id(block_id::SNOW_LAYER).unwrap();
    let air = registry.air();
    let holds = |identifier: &str, states: &[(&str, BlockState)]| {
        let support = registry.get_block_id_with_states(identifier, states).unwrap();
        is_supported(&registry, snow, glam::IVec3::ZERO, |at| Some(if at == glam::IVec3::NEG_Y { support } else { air }))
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
    let held = |cells: &HashMap<IVec3, chorus_block::BlockId>, block| held_faces(&registry, block, IVec3::ZERO, |at| Some(cells.get(&at).copied().unwrap_or(air))).map(|(_, held)| held);

    assert_eq!(held(&world(&[(south, stone)]), vine(1)), Some(1));
    assert_eq!(held(&world(&[(south, leaves)]), vine(1)), Some(1));
    assert_eq!(held(&world(&[(south, honey)]), vine(1)), Some(0));
    assert_eq!(held(&world(&[(south, stone)]), vine(5)), Some(1));
    assert_eq!(held(&world(&[(north, stone), (IVec3::Y, vine(1))]), vine(5)), Some(5));
    assert_eq!(held(&world(&[(IVec3::Y, vine(4))]), vine(1)), Some(0));
    assert!(!is_supported(&registry, vine(1), IVec3::ZERO, |at| Some(world(&[]).get(&at).copied().unwrap_or(air))));
    assert!(is_supported(&registry, vine(1), IVec3::ZERO, |at| Some(world(&[(IVec3::Y, vine(3))]).get(&at).copied().unwrap_or(air))));
}

#[test]
fn a_torch_on_a_block_and_a_wall_torch_break_when_their_support_is_removed() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::component::update_component::UpdateComponent;
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::IVec3;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let torches = [
        block_id::TORCH,
        block_id::SOUL_TORCH,
        block_id::COPPER_TORCH,
        block_id::UNDERWATER_TORCH,
        block_id::COLORED_TORCH_BLUE,
        block_id::COLORED_TORCH_GREEN,
        block_id::COLORED_TORCH_PURPLE,
        block_id::COLORED_TORCH_RED,
    ];
    let walls = [("north", IVec3::NEG_Z), ("south", IVec3::Z), ("west", IVec3::NEG_X), ("east", IVec3::X)];
    for torch in torches {
        let on = |facing: &str| {
            registry
                .get_block_id_with_states(torch, &[("torch_facing_direction", BlockState::Enum(facing.to_owned().into()))])
                .unwrap()
        };
        let supported = |block, support: Option<IVec3>| is_supported(&registry, block, IVec3::ZERO, |at| Some(if Some(at) == support { stone } else { air }));
        assert!(registry.component::<UpdateComponent>(on("top")).is_some(), "{torch} reacts to neighbour changes in the same update");
        assert!(supported(on("top"), Some(IVec3::NEG_Y)), "{torch} stands on a block");
        assert!(!supported(on("top"), None), "{torch} breaks when the block under it is removed");
        assert!(!supported(on("top"), Some(IVec3::Y)), "{torch} does not hang from a block above it");
        for (facing, support) in walls {
            assert!(supported(on(facing), Some(support)), "{torch} on a wall facing {facing} sits on its wall");
            assert!(!supported(on(facing), None), "{torch} on a wall facing {facing} breaks when its wall is removed");
            assert!(!supported(on(facing), Some(IVec3::NEG_Y)), "{torch} on a wall facing {facing} does not stand on the floor");
        }
    }
}

#[test]
fn a_hanging_lantern_breaks_when_the_block_above_is_removed() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
    use chorus_block::component::update_component::UpdateComponent;
    use chorus_block::placement::{Placer, orient};
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::{IVec3, Vec3};
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let ceiling = |at: IVec3| Some(if at == IVec3::Y { stone } else { air });
    for lantern in [block_id::LANTERN, block_id::SOUL_LANTERN, block_id::COPPER_LANTERN] {
        let placer = Placer::new(BlockFace::Down, IVec3::ZERO, Vec3::new(0.5, -1.0, 3.5), 1.8, 0.0, 0.0);
        let hanging = orient(&registry, registry.get_block_id(lantern).unwrap(), &placer, ceiling).unwrap();
        assert_eq!(
            registry.get_permutation(hanging).unwrap().get_state_value("hanging"),
            Some(&BlockState::Bool(true)),
            "{lantern} hangs under the clicked block"
        );
        assert!(registry.component::<UpdateComponent>(hanging).is_some(), "{lantern} reacts to neighbour changes in the same update");
        assert_eq!(registry.component::<SurvivalComponent>(hanging).map(|survival| survival.on_unmet), Some(Unmet::Break));
        assert!(is_supported(&registry, hanging, IVec3::ZERO, ceiling), "{lantern} hangs from the block above");
        assert!(!is_supported(&registry, hanging, IVec3::ZERO, |_| Some(air)), "{lantern} breaks when the block above is removed");
    }
}

#[test]
fn a_hanging_lantern_holds_only_to_a_hopper_facing_down() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::IVec3;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let lantern = registry.get_block_id_with_states(block_id::LANTERN, &[("hanging", BlockState::Bool(true))]).unwrap();
    let hopper = |facing| registry.get_block_id_with_states(block_id::HOPPER, &[("facing_direction", BlockState::Int(facing))]).unwrap();
    let under = |above| is_supported(&registry, lantern, IVec3::ZERO, |at| Some(if at == IVec3::Y { above } else { air }));
    assert!(under(hopper(0)), "a lantern hangs under a hopper facing down");
    assert!(!under(hopper(2)), "a lantern breaks under a hopper facing sideways");
}

#[test]
fn cocoa_breaks_without_its_jungle_log() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
    use chorus_block::placement::{Placer, orient};
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::{IVec3, Vec3};
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let log = registry.get_block_id(block_id::JUNGLE_LOG).unwrap();
    let oak = registry.get_block_id(block_id::OAK_LOG).unwrap();
    let cocoa = registry.get_block_id(block_id::COCOA).unwrap();
    for clicked in BlockFace::HORIZONTAL {
        let trunk = clicked.get_opposite().step(IVec3::ZERO);
        let placer = Placer::new(clicked, IVec3::ZERO, Vec3::new(3.5, 0.0, 3.5), 1.8, 0.0, 0.0);
        let placed = orient(&registry, cocoa, &placer, |_| None).unwrap();
        assert_eq!(registry.component::<SurvivalComponent>(placed).map(|survival| survival.on_unmet), Some(Unmet::Break));
        assert!(
            is_supported(&registry, placed, IVec3::ZERO, |at| Some(if at == trunk { log } else { air })),
            "cocoa grows on the jungle log it was placed on"
        );
        assert!(!is_supported(&registry, placed, IVec3::ZERO, |_| Some(air)), "cocoa breaks when its jungle log is removed");
        assert!(
            !is_supported(&registry, placed, IVec3::ZERO, |at| Some(if at == trunk { oak } else { air })),
            "cocoa does not grow on oak"
        );
    }
}

#[test]
fn a_hanging_sign_hangs_only_from_the_block_above() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::IVec3;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let sign = |hanging| registry.get_block_id_with_states(block_id::OAK_HANGING_SIGN, &[("hanging", BlockState::Bool(hanging))]).unwrap();
    let under = |sign, above| is_supported(&registry, sign, IVec3::ZERO, |at| Some(if at == IVec3::Y { above } else { air }));
    assert!(under(sign(true), stone), "a hanging sign hangs from a solid block");
    assert!(!under(sign(true), air), "a hanging sign breaks without a block above");
    assert!(under(sign(false), air), "an attached sign does not need the block above");
}

#[test]
fn an_ascending_rail_also_needs_support_at_its_raised_side() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::state::block_state::BlockState;
    use chorus_block::support::is_supported;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    use glam::IVec3;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let air = registry.air();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let rail = |direction| registry.get_block_id_with_states(block_id::RAIL, &[("rail_direction", BlockState::Int(direction))]).unwrap();
    let with = |direction, extra: Option<IVec3>| is_supported(&registry, rail(direction), IVec3::ZERO, |at| Some(if at == IVec3::NEG_Y || Some(at) == extra { stone } else { air }));
    assert!(with(0, None), "a flat rail needs only the floor");
    assert!(!with(2, None), "a rail ascending east breaks without a block to the east");
    assert!(with(2, Some(IVec3::X)), "a rail ascending east holds on a block to the east");
    assert!(!with(2, Some(IVec3::NEG_X)), "the raised side is the east one");
    assert!(with(5, Some(IVec3::Z)), "a rail ascending south holds on a block to the south");
}
