use atomicow::CowArc;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::survival_component::{Rule, SurvivalComponent};
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::block_id;
use glam::IVec3;

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

fn named_lists<'a>(rule: &'a Rule, lists: &mut Vec<&'a [CowArc<'static, str>]>) {
    match rule {
        Rule::Named { blocks, .. } => lists.push(blocks),
        Rule::Any(rules) | Rule::All(rules) => rules.iter().for_each(|rule| named_lists(rule, lists)),
        Rule::Not(rule) | Rule::From { rule, .. } | Rule::AnySide(rule) | Rule::EverySide(rule) | Rule::OnFaces { rule, .. } => named_lists(rule, lists),
        _ => {}
    }
}

fn lists(registry: &BlockRegistry) -> Vec<&[CowArc<'static, str>]> {
    let mut lists = Vec::new();
    for block in registry.get_all_block_ids() {
        if let Some(survival) = registry.component::<SurvivalComponent>(block) {
            named_lists(&survival.rule, &mut lists);
        }
    }
    lists
}

#[test]
fn every_named_block_is_registered() {
    let registry = registry();
    for identifier in lists(&registry).into_iter().flatten() {
        assert!(registry.get_block_id(identifier).is_some(), "{identifier}");
    }
}

#[test]
fn no_list_repeats_a_block() {
    for list in lists(&registry()) {
        let mut sorted = list.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), list.len(), "{list:?}");
    }
}

#[test]
fn vegetation_grows_on_dirt_but_not_stone() {
    let registry = registry();
    let grass = registry.get_block_id(block_id::SHORT_GRASS).unwrap();
    let on = |ground: &str| {
        let ground = registry.get_block_id(ground).unwrap();
        chorus_block::support::is_supported(&registry, grass, IVec3::ZERO, |at| Some(if at == IVec3::NEG_Y { ground } else { registry.air() }))
    };
    assert!(on(block_id::DIRT));
    assert!(!on(block_id::STONE));
}

fn clicking(clicked: chorus_core::math::enums::block_face::BlockFace) -> chorus_block::placement::Placer {
    chorus_block::placement::Placer::new(clicked, IVec3::ZERO, glam::Vec3::new(0.5, 0.0, 3.5), 1.8, 0.0, 0.0)
}

fn placed_state(registry: &BlockRegistry, identifier: &str, clicked: chorus_core::math::enums::block_face::BlockFace, state: &str) -> chorus_block::state::block_state::BlockState {
    let placed = chorus_block::placement::orient(registry, registry.get_block_id(identifier).unwrap(), &clicking(clicked), |_| None).unwrap();
    registry.get_permutation(placed).unwrap().get_state_value(state).cloned().unwrap()
}

#[test]
fn a_torch_clicked_on_a_wall_leans_against_that_wall() {
    use chorus_block::state::block_state::BlockState;
    use chorus_core::math::enums::block_face::BlockFace;
    let registry = registry();
    for torch in [block_id::TORCH, block_id::SOUL_TORCH, block_id::REDSTONE_TORCH] {
        for (clicked, facing) in [(BlockFace::North, "south"), (BlockFace::South, "north"), (BlockFace::West, "east"), (BlockFace::East, "west")] {
            assert_eq!(
                placed_state(&registry, torch, clicked, "torch_facing_direction"),
                BlockState::Enum(facing.into()),
                "{torch} clicked on {clicked:?}"
            );
            let placed = chorus_block::placement::orient(&registry, registry.get_block_id(torch).unwrap(), &clicking(clicked), |_| None).unwrap();
            let stone = registry.get_block_id(block_id::STONE).unwrap();
            let wall = clicked.get_opposite().step(IVec3::ZERO);
            assert!(
                chorus_block::support::is_supported(&registry, placed, IVec3::ZERO, |at| Some(if at == wall { stone } else { registry.air() })),
                "{torch} rests on the clicked block"
            );
        }
    }
}

#[test]
fn a_ladder_faces_out_of_the_clicked_side() {
    use chorus_block::state::block_state::BlockState;
    use chorus_core::math::enums::block_face::BlockFace;
    let registry = registry();
    for (clicked, facing) in [(BlockFace::North, 2), (BlockFace::South, 3), (BlockFace::West, 4), (BlockFace::East, 5)] {
        assert_eq!(
            placed_state(&registry, block_id::LADDER, clicked, "facing_direction"),
            BlockState::Int(facing),
            "ladder clicked on {clicked:?}"
        );
    }
    let ladder = registry.get_block_id(block_id::LADDER).unwrap();
    for clicked in [BlockFace::Up, BlockFace::Down] {
        assert_eq!(chorus_block::placement::orient(&registry, ladder, &clicking(clicked), |_| None), None, "ladder clicked on {clicked:?}");
    }
}

#[test]
fn a_ladder_clicked_on_a_wall_that_cannot_hold_it_turns_to_a_side_that_can() {
    use chorus_block::state::block_state::BlockState;
    use chorus_core::math::enums::block_face::BlockFace;
    let registry = registry();
    let stone = registry.get_block_id(block_id::STONE).unwrap();
    let ladder = registry.get_block_id(block_id::LADDER).unwrap();
    let wall = BlockFace::West.step(IVec3::ZERO);
    let placed = chorus_block::placement::orient(&registry, ladder, &clicking(BlockFace::North), |at| Some(if at == wall { stone } else { registry.air() })).unwrap();
    assert_eq!(registry.get_permutation(placed).unwrap().get_state_value("facing_direction"), Some(&BlockState::Int(5)));
}

#[test]
fn a_ladder_does_not_turn_to_glass() {
    use chorus_block::state::block_state::BlockState;
    use chorus_core::math::enums::block_face::BlockFace;
    let registry = registry();
    let glass = registry.get_block_id(block_id::GLASS).unwrap();
    let ladder = registry.get_block_id(block_id::LADDER).unwrap();
    let wall = BlockFace::West.step(IVec3::ZERO);
    let placed = chorus_block::placement::orient(&registry, ladder, &clicking(BlockFace::North), |at| Some(if at == wall { glass } else { registry.air() }));
    let facing = placed.and_then(|placed| registry.get_permutation(placed).unwrap().get_state_value("facing_direction").cloned());
    assert_ne!(facing, Some(BlockState::Int(5)));
}
