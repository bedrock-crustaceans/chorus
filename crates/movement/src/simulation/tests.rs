use super::*;
use crate::{BlockProperties, CollisionWorld, Fluid, InputFlags, MovementInput, MovementState, ParametricSimulator, Pose};
use glam::{IVec3, Vec2, Vec3};
use std::collections::HashSet;

struct TestWorld {
    blocks: HashSet<IVec3>,
    climbable: HashSet<IVec3>,
    water: HashSet<IVec3>,
    bouncy: HashSet<IVec3>,
}

impl CollisionWorld for TestWorld {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        if !self.blocks.contains(&block) {
            return None;
        }
        let origin = block.as_vec3();
        Some((origin, origin + Vec3::ONE))
    }

    fn properties(&self, block: IVec3) -> BlockProperties {
        BlockProperties {
            climbable: self.climbable.contains(&block),
            fluid: self.water.contains(&block).then_some(Fluid::Water),
            bounciness: if self.bouncy.contains(&block) { 1.0 } else { 0.0 },
            ..BlockProperties::with_friction(0.6)
        }
    }
}

fn ground(world: &mut TestWorld, top: i32) {
    for y in 0..top {
        for x in -4..=4 {
            for z in -4..=4 {
                world.blocks.insert(IVec3::new(x, y, z));
            }
        }
    }
}

fn world() -> TestWorld {
    let mut world = TestWorld {
        blocks: HashSet::new(),
        climbable: HashSet::new(),
        water: HashSet::new(),
        bouncy: HashSet::new(),
    };
    ground(&mut world, 4);
    world
}

fn ladder(world: &mut TestWorld, x: i32, z: i32) {
    for y in 4..8 {
        world.climbable.insert(IVec3::new(x, y, z));
    }
}

fn input(move_vector: Vec2) -> MovementInput {
    MovementInput {
        move_vector,
        rotation: Vec2::ZERO,
        ..MovementInput::default()
    }
}

fn state_at(position: Vec3, on_ground: bool) -> MovementState {
    MovementState {
        position,
        on_ground,
        ..MovementState::default()
    }
}

#[test]
fn a_dropped_player_settles_on_the_ground() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    let mut on_ground = false;
    for _ in 0..400 {
        let out = simulator.step(&mut state, &input(Vec2::ZERO), &world);
        on_ground = out.on_ground;
        if on_ground && out.velocity == Vec3::ZERO {
            break;
        }
    }
    assert!(on_ground);
    assert!((state.position.y - 4.0).abs() < 1e-3, "settled at {}", state.position);
}

#[test]
fn walking_moves_forward_at_walk_speed() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let forward = input(Vec2::new(0.0, 1.0));
    for _ in 0..40 {
        simulator.step(&mut state, &forward, &world);
    }
    let start = state.position.z;
    for _ in 0..20 {
        simulator.step(&mut state, &forward, &world);
    }
    let per_tick = (state.position.z - start) / 20.0;
    assert!((0.19..0.24).contains(&per_tick), "walk speed {per_tick}");
}

#[test]
fn jumping_lifts_the_player() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut jump = input(Vec2::ZERO);
    jump.flags = InputFlags {
        jumping: true,
        ..InputFlags::default()
    };
    let out = simulator.step(&mut state, &jump, &world);
    assert!(!out.on_ground);
    assert!(out.position.y > 4.4, "jump position {}", out.position.y);
}

#[test]
fn sprinting_is_faster_than_walking() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();

    let mut walking = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let forward = input(Vec2::new(0.0, 1.0));
    for _ in 0..20 {
        simulator.step(&mut walking, &forward, &world);
    }

    let mut sprinting = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut sprint = input(Vec2::new(0.0, 1.0));
    sprint.flags = InputFlags {
        sprinting: true,
        start_sprinting: true,
        ..InputFlags::default()
    };
    for _ in 0..20 {
        simulator.step(&mut sprinting, &sprint, &world);
    }

    assert!(sprinting.position.z > walking.position.z + 0.1);
}

#[test]
fn sneaking_is_slower_than_walking() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();

    let mut walking = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let forward = input(Vec2::new(0.0, 1.0));
    for _ in 0..20 {
        simulator.step(&mut walking, &forward, &world);
    }

    let mut sneaking = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut sneak = input(Vec2::new(0.0, 1.0));
    sneak.flags = InputFlags {
        sneaking: true,
        start_sneaking: true,
        ..InputFlags::default()
    };
    for _ in 0..20 {
        simulator.step(&mut sneaking, &sneak, &world);
    }

    assert!(sneaking.position.z < walking.position.z);
}

#[test]
fn flying_ascends_and_moves_forward() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    let mut fly = input(Vec2::new(0.0, 1.0));
    fly.flags = InputFlags {
        ascend: true,
        ..InputFlags::default()
    };
    let out = simulator.step(&mut state, &fly, &world);
    assert!(out.velocity.y > 0.0 && out.velocity.y < 0.5, "vertical fly should accelerate gradually, got {}", out.velocity.y);
    assert!(out.velocity.z > 0.0, "horizontal fly velocity {}", out.velocity.z);
    assert!(out.position.y > 10.0, "ascended to {}", out.position.y);
}

#[test]
fn creative_sprint_flight_keeps_accelerating_when_ascend_stops() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    state.creative = true;
    let mut forward = input(Vec2::new(0.0, 1.0));
    forward.flags = InputFlags {
        sprinting: true,
        ascend: true,
        ..InputFlags::default()
    };
    for _ in 0..9 {
        simulator.step(&mut state, &forward, &world);
    }
    let mut previous = state.position;
    let mut deltas = Vec::new();
    forward.flags.ascend = false;
    for _ in 0..4 {
        simulator.step(&mut state, &forward, &world);
        deltas.push(state.position - previous);
        previous = state.position;
    }
    let expected = [0.225, 0.135, 0.081, 0.0486];
    for (delta, expected) in deltas.iter().zip(expected) {
        assert!((delta.y - expected).abs() < 0.01, "vertical delta {} expected {}", delta.y, expected);
    }
    assert!(deltas.windows(2).all(|pair| pair[1].z > pair[0].z), "horizontal deltas {:?}", deltas);
}

#[test]
fn creative_flight_slows_vertically_and_horizontally_only_when_idle() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    state.creative = true;
    state.velocity = Vec3::new(0.0, 0.0, 0.5);
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!(state.velocity.z < 0.5 * 0.91 * 0.4, "idle creative friction, got {}", state.velocity.z);
}

#[test]
fn flying_does_not_apply_gravity() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    let idle = input(Vec2::ZERO);
    for _ in 0..10 {
        simulator.step(&mut state, &idle, &world);
    }
    assert!((state.position.y - 10.0).abs() < 1e-3, "hovered at {}", state.position.y);
}

#[test]
fn climbing_a_ladder_ascends() {
    let mut world = world();
    ladder(&mut world, 1, 0);
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(1.5, 4.0, 0.5), true);
    let mut climb = input(Vec2::ZERO);
    climb.flags = InputFlags {
        jump_held: true,
        ..InputFlags::default()
    };
    for _ in 0..20 {
        simulator.step(&mut state, &climb, &world);
    }
    assert!(state.position.y > 6.0, "climbed to {}", state.position.y);
}

#[test]
fn no_clip_passes_through_blocks() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 5.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    state.no_clip = true;
    let mut fly = input(Vec2::ZERO);
    fly.flags = InputFlags {
        descend: true,
        ..InputFlags::default()
    };
    for _ in 0..5 {
        simulator.step(&mut state, &fly, &world);
    }
    assert!(state.position.y < 4.0, "descended through the floor to {}", state.position.y);
}

#[test]
fn gliding_descends_gradually() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    state.gliding = true;
    state.velocity = Vec3::new(0.0, 0.0, 1.0);
    let glide = input(Vec2::ZERO);
    for _ in 0..20 {
        simulator.step(&mut state, &glide, &world);
    }
    assert!(state.position.z > 2.0, "glided forward to {}", state.position);
    assert!(state.position.y < 10.0, "descended to {}", state.position.y);
}

#[test]
fn a_swimmer_rises_when_jumping() {
    let mut world = world();
    for y in 4..6 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.5, 0.5), false);
    let mut swim = input(Vec2::ZERO);
    swim.flags = InputFlags {
        jump_held: true,
        ..InputFlags::default()
    };
    for _ in 0..20 {
        simulator.step(&mut state, &swim, &world);
    }
    assert!(state.position.y > 5.0, "swam up to {}", state.position.y);
}

#[test]
fn a_floating_player_sinks_slowly() {
    let mut world = world();
    for y in 4..6 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 5.5, 0.5), false);
    let idle = input(Vec2::ZERO);
    for _ in 0..20 {
        simulator.step(&mut state, &idle, &world);
    }
    assert!(state.position.y < 5.5, "sank to {}", state.position.y);
    assert!(state.position.y > 4.5, "sank too fast to {}", state.position.y);
}

#[test]
fn knockback_overrides_velocity_and_is_consumed() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    state.knockback = Some(Vec3::new(0.0, 0.0, -2.0));
    let out = simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!(out.velocity.z < -1.0, "knockback applied {}", out.velocity);
    assert!(state.knockback.is_none(), "knockback consumed");
}

#[test]
fn landing_on_slime_bounces_up() {
    let mut world = world();
    for x in -4..=4 {
        for z in -4..=4 {
            world.bouncy.insert(IVec3::new(x, 3, z));
        }
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 5.0, 0.5), false);
    state.velocity = Vec3::new(0.0, -2.0, 0.0);
    let out = simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!(out.velocity.y > 0.0, "bounced with velocity {}", out.velocity.y);
}

#[test]
fn sneaking_uses_the_short_hitbox() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut sneak = input(Vec2::ZERO);
    sneak.flags.start_sneaking = true;
    simulator.step(&mut state, &sneak, &world);
    assert_eq!(state.pose, Pose::Sneaking);
}

#[test]
fn a_low_ceiling_forces_crawling() {
    let mut world = world();
    world.blocks.insert(IVec3::new(0, 5, 0));
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert_eq!(state.pose, Pose::Compact);
}

#[test]
fn standing_up_is_allowed_once_the_ceiling_is_gone() {
    let mut world = world();
    world.blocks.insert(IVec3::new(0, 5, 0));
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    world.blocks.remove(&IVec3::new(0, 5, 0));
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert_eq!(state.pose, Pose::Standing);
}

#[test]
fn a_swim_request_in_deep_water_starts_swimming() {
    let mut world = world();
    for y in 4..9 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), false);
    let mut start = input(Vec2::ZERO);
    start.flags.start_swimming = true;
    simulator.step(&mut state, &start, &world);
    assert!(state.swimming);
    assert_eq!(state.pose, Pose::Compact);
}

#[test]
fn walking_in_water_does_not_swim() {
    let mut world = world();
    for y in 4..9 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), false);
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!(!state.swimming);
}

#[test]
fn a_swimmer_dives_where_they_look() {
    let mut world = world();
    for y in 4..30 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.swimming = true;
    state.sprinting = true;
    let mut dive = input(Vec2::ZERO);
    dive.rotation = Vec2::new(60.0, 0.0);
    for _ in 0..10 {
        simulator.step(&mut state, &dive, &world);
    }
    assert!(state.position.y < 19.0, "dived to {}", state.position.y);
}

#[test]
fn a_swimmer_looking_up_without_jumping_stops_rising() {
    let mut world = world();
    for y in 4..30 {
        world.water.insert(IVec3::new(0, y, 0));
    }
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.swimming = true;
    state.sprinting = true;
    let mut look_up = input(Vec2::ZERO);
    look_up.rotation = Vec2::new(-60.0, 0.0);
    for _ in 0..10 {
        simulator.step(&mut state, &look_up, &world);
    }
    assert!(state.position.y < 20.0, "rose to {}", state.position.y);
}

#[test]
fn a_swim_request_out_of_water_is_dropped() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut start = input(Vec2::ZERO);
    start.flags.start_swimming = true;
    simulator.step(&mut state, &start, &world);
    assert!(!state.swimming);
    assert_eq!(state.pose, Pose::Standing);
}

#[test]
fn a_crawl_request_uses_the_compact_box_until_stopped() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let mut start = input(Vec2::ZERO);
    start.flags.start_crawling = true;
    simulator.step(&mut state, &start, &world);
    assert_eq!(state.pose, Pose::Compact);
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert_eq!(state.pose, Pose::Compact);
    let mut stop = input(Vec2::ZERO);
    stop.flags.stop_crawling = true;
    simulator.step(&mut state, &stop, &world);
    assert_eq!(state.pose, Pose::Standing);
}

#[test]
fn a_higher_jump_strength_jumps_higher() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let mut jump = input(Vec2::ZERO);
    jump.flags.jumping = true;
    let apex = |strength: f32| {
        let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
        state.attributes.jump_strength = strength;
        let mut top = state.position.y;
        for tick in 0..30 {
            let step_input = if tick == 0 { jump } else { input(Vec2::ZERO) };
            simulator.step(&mut state, &step_input, &world);
            top = top.max(state.position.y);
        }
        top
    };
    assert!(apex(0.84) > apex(0.42) + 0.5);
}

#[test]
fn a_higher_speed_attribute_walks_faster() {
    let world = world();
    let simulator = ParametricSimulator::vanilla();
    let travelled = |speed: f32| {
        let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
        state.attributes.speed = speed;
        for _ in 0..10 {
            simulator.step(&mut state, &input(Vec2::new(0.0, 1.0)), &world);
        }
        state.position.z - 0.5
    };
    assert!(travelled(0.2) > travelled(0.1) * 1.5);
}

#[test]
fn dimensions_follow_the_pose_table() {
    let body = crate::profile::vanilla::parameters().body;
    assert!((body.dimensions(Pose::Standing).eye_height - 1.62001).abs() < 1e-6);
    assert!((body.dimensions(Pose::Sneaking).eye_height - 1.27001).abs() < 1e-6);
    assert!((body.dimensions(Pose::Compact).eye_height - 0.2).abs() < 1e-6);
    assert_eq!(body.dimensions(Pose::Compact).height, body.compact_height);
}

#[test]
fn custom_parameters_change_the_behaviour() {
    let world = world();
    let mut parameters = crate::profile::vanilla::parameters();
    parameters.ground.gravity = 0.0;
    parameters.ground.vertical_drag = 1.0;
    let simulator = ParametricSimulator::new(parameters);
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    for _ in 0..20 {
        simulator.step(&mut state, &input(Vec2::ZERO), &world);
    }
    assert!((state.position.y - 10.0).abs() < 1e-3);
}

fn pool() -> TestWorld {
    let mut world = world();
    for y in 4..40 {
        for x in -4..=4 {
            for z in -4..=4 {
                world.water.insert(IVec3::new(x, y, z));
            }
        }
    }
    world
}

#[test]
fn water_gravity_applies_before_the_move_and_drag_after() {
    let world = pool();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    let mut displacements = Vec::new();
    for _ in 0..4 {
        let before = state.position.y;
        simulator.step(&mut state, &input(Vec2::ZERO), &world);
        displacements.push(state.position.y - before);
    }
    let expected = [-0.005, -0.009, -0.0122, -0.0148];
    for (actual, expected) in displacements.iter().zip(expected) {
        assert!((actual - expected).abs() < 5e-4, "displacements {displacements:?}");
    }
}

#[test]
fn entering_water_at_speed_moves_by_the_incoming_velocity_then_slows() {
    let world = pool();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.velocity = Vec3::new(0.0, -0.58, 0.0);
    let output = simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!((state.position.y - (20.0 - 0.585)).abs() < 1e-3, "moved to {}", state.position.y);
    assert!((output.velocity.y - -0.468).abs() < 1e-3, "velocity {}", output.velocity.y);
}

#[test]
fn a_sprinting_swimmer_keeps_more_horizontal_momentum() {
    let world = pool();
    let simulator = ParametricSimulator::vanilla();
    let run = |sprinting: bool| {
        let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
        state.velocity = Vec3::new(0.0, 0.0, 0.27);
        state.sprinting = sprinting;
        simulator.step(&mut state, &input(Vec2::new(0.0, 1.0)), &world).velocity.z
    };
    let sprinting = run(true);
    let walking = run(false);
    assert!(sprinting > walking, "{sprinting} vs {walking}");
    assert!((sprinting - 0.9 * (0.27 + 0.02)).abs() < 2e-3, "sprint velocity {sprinting}");
    assert!((walking - 0.8 * (0.27 + 0.02)).abs() < 2e-3, "walk velocity {walking}");
}

#[test]
fn a_swimmer_at_the_surface_keeps_swimming_while_the_head_is_dry() {
    let mut world = world();
    world.water.insert(IVec3::new(0, 4, 0));
    world.water.insert(IVec3::new(0, 5, 0));
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 5.0, 0.5), false);
    state.swimming = true;
    simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert!(state.swimming);
}

#[test]
fn a_flying_creative_player_ignores_water() {
    let world = pool();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.may_fly = true;
    state.flying = true;
    state.creative = true;
    let output = simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert_eq!(output.medium, crate::MovementMedium::Flight);
    assert!(state.position.y > 19.99, "flying player sank to {}", state.position.y);
}

#[test]
fn a_creative_player_falling_into_water_is_in_water_not_flight() {
    let world = pool();
    let simulator = ParametricSimulator::vanilla();
    let mut state = state_at(Vec3::new(0.5, 20.0, 0.5), false);
    state.may_fly = true;
    state.creative = true;
    let output = simulator.step(&mut state, &input(Vec2::ZERO), &world);
    assert_eq!(output.medium, crate::MovementMedium::Water);
}
