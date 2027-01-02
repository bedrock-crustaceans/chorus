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

mod turning {
    use super::registry;
    use chorus_block::BlockId;
    use chorus_block::block_registry::BlockRegistry;
    use chorus_block::component::placed_state_component::PlacedStateComponent;
    use chorus_block::component::placement_component::PlacementComponent;
    use chorus_block::component::stacking_component::StackingComponent;
    use chorus_block::component::upper_half_component::UpperHalfComponent;
    use chorus_block::component::wall_variant_component::WallVariantComponent;
    use chorus_block::placement::{Placer, orient};
    use chorus_block::shape;
    use chorus_block::stacking::{stacked, upper_half};
    use chorus_block::state::block_state::BlockState;
    use chorus_core::math::enums::block_face::BlockFace::{self, Down, East, North, South, Up, West};
    use chorus_vanilla_data::block_id;
    use glam::{IVec3, Vec3};

    const LOOKS: [(BlockFace, f32); 4] = [(South, 0.0), (West, 90.0), (North, 180.0), (East, 270.0)];

    struct Click {
        face: BlockFace,
        height: f32,
        yaw: f32,
    }

    fn floor(yaw: f32) -> Click {
        Click { face: Up, height: 1.0, yaw }
    }

    fn side(face: BlockFace, height: f32) -> Click {
        Click { face, height, yaw: 0.0 }
    }

    fn block(registry: &BlockRegistry, identifier: &str) -> BlockId {
        registry.get_block_id(identifier).unwrap()
    }

    fn placed_among(registry: &BlockRegistry, identifier: &str, click: Click, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
        let placer = Placer::new(click.face, IVec3::ZERO, Vec3::new(0.5, 0.0, 9.5), 1.8, click.yaw, 0.0).clicking_at(Vec3::new(0.5, click.height, 0.5));
        orient(registry, block(registry, identifier), &placer, block_at)
    }

    fn placed(registry: &BlockRegistry, identifier: &str, click: Click) -> BlockId {
        placed_among(registry, identifier, click, |_| None).unwrap()
    }

    fn state(registry: &BlockRegistry, block: BlockId, name: &str) -> BlockState {
        registry.get_permutation(block).unwrap().get_state_value(name).cloned().unwrap()
    }

    fn named(value: &'static str) -> BlockState {
        BlockState::Enum(value.into())
    }

    #[test]
    fn every_placement_rule_names_states_its_block_has() {
        let registry = registry();
        for id in registry.get_all_block_ids() {
            let permutation = registry.get_permutation(id).unwrap();
            let name = permutation.get_identifier();
            if let Some(placement) = registry.component::<PlacementComponent>(id) {
                for turn in [Some(&placement.turn), placement.second.as_ref()].into_iter().flatten() {
                    let current = permutation
                        .get_state_value(turn.orientation.state())
                        .unwrap_or_else(|| panic!("{name} lacks {}", turn.orientation.state()));
                    for face in turn.orientation.faces() {
                        let value = turn.orientation.value_for(face, 0, current).unwrap();
                        assert!(registry.with_state(id, turn.orientation.state(), value).is_some(), "{name} {face:?}");
                    }
                }
            }
            if let Some(placed) = registry.component::<PlacedStateComponent>(id) {
                assert!(registry.with_state(id, &placed.state, placed.value.clone()).is_some(), "{name}");
            }
            if let Some(half) = registry.component::<UpperHalfComponent>(id) {
                assert!(registry.with_state(id, &half.state, BlockState::Bool(true)).is_some(), "{name}");
            }
            if let Some(wall) = registry.component::<WallVariantComponent>(id) {
                assert!(registry.get_block_id(&wall.block).is_some(), "{name}");
            }
            match registry.component::<StackingComponent>(id) {
                Some(StackingComponent::Counted { state, values }) => values.iter().for_each(|value| assert!(registry.with_state(id, state, value.clone()).is_some(), "{name} {value:?}")),
                Some(StackingComponent::Doubled { block }) => assert!(registry.get_block_id(block).is_some(), "{name}"),
                _ => {}
            }
        }
    }

    #[test]
    fn stairs_climb_away_from_the_player() {
        let registry = registry();
        for ((look, yaw), direction) in LOOKS.into_iter().zip([2, 1, 3, 0]) {
            let stairs = placed(&registry, block_id::OAK_STAIRS, floor(yaw));
            assert_eq!(state(&registry, stairs, "weirdo_direction"), BlockState::Int(direction), "looking {look:?}");
        }
    }

    #[test]
    fn the_clicked_half_turns_stairs_trapdoors_and_slabs_upside_down() {
        let registry = registry();
        for (face, height, top) in [(Up, 1.0, false), (Down, 0.0, true), (North, 0.25, false), (North, 0.5, false), (East, 0.75, true)] {
            for identifier in [block_id::OAK_STAIRS, block_id::TRAPDOOR] {
                let turned = placed(&registry, identifier, side(face, height));
                assert_eq!(state(&registry, turned, "upside_down_bit"), BlockState::Bool(top), "{identifier} {face:?} {height}");
            }
            let slab = placed(&registry, block_id::OAK_SLAB, side(face, height));
            assert_eq!(state(&registry, slab, "minecraft:vertical_half"), named(if top { "top" } else { "bottom" }), "{face:?} {height}");
        }
    }

    #[test]
    fn trapdoors_hinge_away_from_the_player() {
        let registry = registry();
        for ((look, yaw), direction) in LOOKS.into_iter().zip([3, 0, 2, 1]) {
            let trapdoor = placed(&registry, block_id::TRAPDOOR, floor(yaw));
            assert_eq!(state(&registry, trapdoor, "direction"), BlockState::Int(direction), "looking {look:?}");
        }
    }

    #[test]
    fn pillars_follow_the_clicked_face() {
        let registry = registry();
        for (face, axis) in [(Up, "y"), (Down, "y"), (North, "z"), (South, "z"), (West, "x"), (East, "x")] {
            for identifier in [block_id::OAK_LOG, block_id::HAY_BLOCK, block_id::QUARTZ_PILLAR, block_id::IRON_CHAIN] {
                assert_eq!(state(&registry, placed(&registry, identifier, side(face, 0.5)), "pillar_axis"), named(axis), "{identifier} {face:?}");
            }
        }
    }

    #[test]
    fn furnaces_face_the_player_and_anvils_stand_sideways() {
        let registry = registry();
        for ((look, yaw), (toward, left)) in LOOKS.into_iter().zip([("north", "east"), ("east", "south"), ("south", "west"), ("west", "north")]) {
            for identifier in [block_id::FURNACE, block_id::LECTERN, block_id::FENCE_GATE, block_id::CAMPFIRE] {
                let turned = placed(&registry, identifier, floor(yaw));
                assert_eq!(state(&registry, turned, "minecraft:cardinal_direction"), named(toward), "{identifier} looking {look:?}");
            }
            let anvil = placed(&registry, block_id::ANVIL, floor(yaw));
            assert_eq!(state(&registry, anvil, "minecraft:cardinal_direction"), named(left), "looking {look:?}");
        }
    }

    #[test]
    fn rods_point_out_of_the_clicked_face() {
        let registry = registry();
        for (face, end_rod, lightning_rod) in [(Down, 0, 0), (Up, 1, 1), (North, 3, 2), (South, 2, 3), (West, 5, 4), (East, 4, 5)] {
            let facing = |identifier| state(&registry, placed(&registry, identifier, side(face, 0.5)), "facing_direction");
            assert_eq!(facing(block_id::END_ROD), BlockState::Int(end_rod), "{face:?}");
            assert_eq!(facing(block_id::LIGHTNING_ROD), BlockState::Int(lightning_rod), "{face:?}");
        }
    }

    #[test]
    fn a_head_does_not_hang_from_a_ceiling() {
        let registry = registry();
        assert_eq!(placed_among(&registry, block_id::CREEPER_HEAD, side(Down, 0.0), |_| None), None);
        assert_eq!(state(&registry, placed(&registry, block_id::CREEPER_HEAD, side(West, 0.5)), "facing_direction"), BlockState::Int(4));
    }

    #[test]
    fn a_bell_hangs_between_two_walls() {
        let registry = registry();
        let stone = block(&registry, block_id::STONE);
        let attachment = |click: Click, walls: &[BlockFace]| {
            let bell = placed_among(&registry, block_id::BELL, click, |at| {
                Some(if walls.iter().any(|wall| wall.step(IVec3::ZERO) == at) { stone } else { registry.air() })
            });
            state(&registry, bell.unwrap(), "attachment")
        };
        assert_eq!(attachment(floor(0.0), &[Down]), named("standing"));
        assert_eq!(attachment(side(Down, 0.0), &[Up]), named("hanging"));
        assert_eq!(attachment(side(North, 0.5), &[South]), named("side"));
        assert_eq!(attachment(side(North, 0.5), &[South, North]), named("multiple"));
    }

    #[test]
    fn a_crafter_above_the_player_points_down_and_keeps_its_top_toward_them() {
        let registry = registry();
        let crafter = |height: i32, yaw: f32| {
            let placer = Placer::new(Up, IVec3::new(0, height, 0), Vec3::new(0.5, 0.0, 0.5), 1.8, yaw, 0.0);
            state(&registry, orient(&registry, block(&registry, block_id::CRAFTER), &placer, |_| None).unwrap(), "orientation")
        };
        assert_eq!(crafter(1, 90.0), named("east_up"));
        assert_eq!(crafter(4, 0.0), named("down_north"));
        assert_eq!(crafter(-1, 270.0), named("up_west"));
    }

    #[test]
    fn a_coral_fan_on_a_wall_becomes_a_wall_fan() {
        let registry = registry();
        let fan = placed(&registry, block_id::TUBE_CORAL_FAN, side(East, 0.5));
        assert_eq!(registry.get_permutation(fan).unwrap().get_identifier(), block_id::TUBE_CORAL_WALL_FAN);
        assert_eq!(state(&registry, fan, "coral_direction"), BlockState::Int(1));
        let standing = placed(&registry, block_id::TUBE_CORAL_FAN, floor(90.0));
        assert_eq!(state(&registry, standing, "coral_fan_direction"), BlockState::Int(1));
    }

    #[test]
    fn placed_leaves_never_decay() {
        let registry = registry();
        let leaves = placed(&registry, block_id::OAK_LEAVES, floor(0.0));
        assert_eq!(state(&registry, leaves, "persistent_bit"), BlockState::Bool(true));
    }

    #[test]
    fn a_slab_doubles_on_its_open_side_only() {
        let registry = registry();
        let bottom = placed(&registry, block_id::OAK_SLAB, floor(0.0));
        let top = placed(&registry, block_id::OAK_SLAB, side(Down, 0.0));
        let stack = |present: BlockId, face: BlockFace| {
            stacked(&registry, bottom, IVec3::ZERO, face, |at| Some(if at == IVec3::ZERO { present } else { registry.air() })).map(|stack| (stack.position, stack.block))
        };
        let double = block(&registry, block_id::OAK_DOUBLE_SLAB);
        assert_eq!(stack(bottom, Up), Some((IVec3::ZERO, double)));
        assert_eq!(stack(top, Down), Some((IVec3::ZERO, double)));
        assert_eq!(stack(bottom, North), None);
        assert_eq!(stack(top, Up), None);
        assert_eq!(stack(block(&registry, block_id::SPRUCE_SLAB), Up), None);
    }

    #[test]
    fn counted_blocks_stack_until_they_are_full() {
        let registry = registry();
        for (identifier, most) in [
            (block_id::CANDLE, 4),
            (block_id::SEA_PICKLE, 4),
            (block_id::PINK_PETALS, 4),
            (block_id::TURTLE_EGG, 4),
            (block_id::SNOW_LAYER, 8),
        ] {
            let mut present = block(&registry, identifier);
            let mut count = 1;
            while let Some(stack) = stacked(&registry, present, IVec3::ZERO, Up, |at| Some(if at == IVec3::ZERO { present } else { registry.air() })) {
                present = stack.block;
                count += 1;
            }
            assert_eq!(count, most, "{identifier}");
        }
    }

    #[test]
    fn a_vine_clings_to_the_clicked_wall_and_then_to_the_others() {
        let registry = registry();
        let stone = block(&registry, block_id::STONE);
        let walls = [South.step(IVec3::ZERO), East.step(IVec3::ZERO)];
        let around = |at: IVec3| Some(if walls.contains(&at) { stone } else { registry.air() });
        let vine = placed_among(&registry, block_id::VINE, side(North, 0.5), around).unwrap();
        assert_eq!(state(&registry, vine, "vine_direction_bits"), BlockState::Int(1));
        let with_vine = |present: BlockId| move |at: IVec3| if at == IVec3::ZERO { Some(present) } else { around(at) };
        let both = stacked(&registry, vine, IVec3::ZERO, North, with_vine(vine)).unwrap().block;
        assert_eq!(state(&registry, both, "vine_direction_bits"), BlockState::Int(9));
        assert_eq!(stacked(&registry, vine, IVec3::ZERO, North, with_vine(both)), None);
    }

    #[test]
    fn only_the_lower_half_of_a_tall_plant_brings_an_upper_half() {
        let registry = registry();
        let lower = block(&registry, block_id::SUNFLOWER);
        let upper = upper_half(&registry, lower).unwrap();
        assert_eq!(state(&registry, upper, "upper_block_bit"), BlockState::Bool(true));
        assert_eq!(upper_half(&registry, upper), None);
    }

    #[test]
    fn a_dripstone_narrows_toward_its_tip() {
        let registry = registry();
        let standing = placed(&registry, block_id::POINTED_DRIPSTONE, floor(0.0));
        let hanging = placed(&registry, block_id::POINTED_DRIPSTONE, side(Down, 0.0));
        let thickness = |block: BlockId, y: i32, column: &[BlockId]| {
            let shaped = shape::resolve(&registry, block, IVec3::new(0, y, 0), |at| column.get(at.y as usize).copied().or(Some(registry.air())));
            state(&registry, shaped, "dripstone_thickness")
        };
        let column = [standing; 4];
        for (y, name) in ["base", "middle", "frustum", "tip"].into_iter().enumerate() {
            assert_eq!(thickness(standing, y as i32, &column), named(name), "{y}");
        }
        assert_eq!(thickness(standing, 0, &[standing, hanging]), named("merge"));
        assert_eq!(thickness(hanging, 1, &[standing, hanging]), named("merge"));
    }
}
