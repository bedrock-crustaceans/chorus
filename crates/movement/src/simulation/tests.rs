use super::*;
use crate::state::{InputFlags, MovementMedium, TravelType};
use crate::world::{BlockProperties, BubbleColumn, Fluid, Liquid};
use crate::{Pose, profile};
use glam::{IVec3, Vec2, Vec3};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    solid: HashMap<IVec3, (Vec3, Vec3)>,
    shapes: HashMap<IVec3, Vec<(Vec3, Vec3)>>,
    properties: HashMap<IVec3, BlockProperties>,
}

impl TestWorld {
    fn floor(top: i32) -> Self {
        let mut world = Self::default();
        world.fill(IVec3::new(-8, 0, -8), IVec3::new(8, top - 1, 8), BlockProperties::with_friction(0.6));
        world
    }

    fn set(&mut self, block: IVec3, properties: BlockProperties) {
        if properties.blocks_motion {
            let origin = block.as_vec3();
            self.solid.insert(block, (origin, origin + Vec3::ONE));
        } else {
            self.solid.remove(&block);
        }
        self.properties.insert(block, properties);
    }

    fn set_shape(&mut self, block: IVec3, volumes: &[(Vec3, Vec3)]) {
        let origin = block.as_vec3();
        let placed: Vec<(Vec3, Vec3)> = volumes.iter().map(|(min, max)| (origin + *min, origin + *max)).collect();
        let bounds = placed.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), (min, max)| (low.min(*min), high.max(*max)));
        self.solid.insert(block, bounds);
        self.shapes.insert(block, placed);
        self.properties.insert(block, BlockProperties::with_friction(0.6));
    }

    fn fill(&mut self, from: IVec3, to: IVec3, properties: BlockProperties) {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                for x in from.x..=to.x {
                    self.set(IVec3::new(x, y, z), properties);
                }
            }
        }
    }

    fn water(depth: u8) -> BlockProperties {
        BlockProperties {
            liquid: Some(Liquid { fluid: Fluid::Water, depth }),
            is_air: false,
            ..BlockProperties::AIR
        }
    }

    fn pool(top: i32) -> Self {
        let mut world = Self::floor(1);
        world.fill(IVec3::new(-8, 1, -8), IVec3::new(8, top - 1, 8), Self::water(0));
        world
    }
}

impl CollisionWorld for TestWorld {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        self.solid.get(&block).copied()
    }

    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        match self.shapes.get(&block) {
            Some(volumes) => volumes.iter().for_each(|(min, max)| visit(*min, *max)),
            None => {
                if let Some((min, max)) = self.collision_box(block) {
                    visit(min, max);
                }
            }
        }
    }

    fn properties(&self, block: IVec3) -> BlockProperties {
        self.properties.get(&block).copied().unwrap_or(BlockProperties::AIR)
    }
}

fn simulator() -> ParametricSimulator {
    ParametricSimulator::vanilla()
}

fn forward() -> MovementInput {
    MovementInput {
        analog_move_vector: Vec2::new(0.0, 1.0),
        ..MovementInput::default()
    }
}

fn idle() -> MovementInput {
    MovementInput::default()
}

fn with_flags(flags: InputFlags) -> MovementInput {
    MovementInput { flags, ..MovementInput::default() }
}

fn state_at(position: Vec3, on_ground: bool) -> MovementState {
    MovementState {
        position,
        on_ground,
        ..MovementState::default()
    }
}

fn run(state: &mut MovementState, input: &MovementInput, world: &TestWorld, ticks: usize) {
    for _ in 0..ticks {
        simulator().step(state, input, world);
    }
}

fn close(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() < 1e-4
}

#[test]
fn a_dropped_player_lands_on_the_floor() {
    let world = TestWorld::floor(4);
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    run(&mut state, &idle(), &world, 100);
    assert!(state.on_ground);
    assert_eq!(state.position.y, 4.0);
    assert_eq!(state.travel, TravelType::Ground);
}

#[test]
fn falling_applies_gravity_then_vertical_drag() {
    let world = TestWorld::default();
    let mut state = state_at(Vec3::new(0.5, 100.0, 0.5), false);
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.position.y, 100.0);
    assert!(close(state.velocity.y, -0.08 * 0.98));
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.position.y, 100.0 - 0.0784));
    assert!(close(state.velocity.y, (-0.0784 - 0.08) * 0.98));
}

#[test]
fn standing_still_keeps_the_ground_contact() {
    let world = TestWorld::floor(4);
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    run(&mut state, &idle(), &world, 5);
    assert!(state.on_ground);
    assert_eq!(state.position.y, 4.0);
    assert_eq!(state.velocity.y, -0.08 * 0.98);
}

#[test]
fn walking_reaches_the_ground_terminal_speed() {
    let world = TestWorld::floor(4);
    let mut state = state_at(Vec3::new(0.5, 4.0, -7.5), true);
    run(&mut state, &forward(), &world, 40);
    let terminal = 0.1 * 0.98 * 0.546 / (1.0 - 0.546);
    assert!(close(state.velocity.z, terminal), "{}", state.velocity.z);
}

#[test]
fn sprinting_multiplies_the_ground_speed_attribute() {
    let world = TestWorld::floor(4);
    let mut state = MovementState {
        sprinting: true,
        ..state_at(Vec3::new(0.5, 4.0, -7.5), true)
    };
    run(&mut state, &forward(), &world, 40);
    let terminal = 0.13 * 0.98 * 0.546 / (1.0 - 0.546);
    assert!(close(state.velocity.z, terminal), "{}", state.velocity.z);
}

#[test]
fn slipperier_ground_reduces_the_impulse() {
    let mut world = TestWorld::floor(4);
    world.fill(IVec3::new(-8, 3, -8), IVec3::new(8, 3, 8), BlockProperties::with_friction(0.98));
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    simulator().step(&mut state, &forward(), &world);
    let friction = 0.98 * 0.91;
    let ratio = 0.546_000_06 / friction;
    let impulse = 0.1 * ratio * ratio * ratio * 0.98;
    assert!(close(state.velocity.z, impulse * friction), "{}", state.velocity.z);
}

#[test]
fn air_speed_ignores_the_movement_attribute() {
    let world = TestWorld::default();
    let mut state = MovementState {
        attributes: crate::MovementAttributes {
            speed: 5.0,
            ..profile::vanilla::attributes()
        },
        ..state_at(Vec3::new(0.5, 100.0, 0.5), false)
    };
    simulator().step(&mut state, &forward(), &world);
    assert!(close(state.velocity.z, 0.02 * 0.98 * 0.91));
}

#[test]
fn a_jump_sets_the_vertical_speed_and_waits_for_the_delay() {
    let world = TestWorld::floor(4);
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    let jump = with_flags(InputFlags {
        jump_held: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &jump, &world);
    assert!(close(state.position.y, 4.42));
    assert!(close(state.velocity.y, (0.42 - 0.08) * 0.98));
    assert_eq!(state.jump_delay, 10);
    simulator().step(&mut state, &jump, &world);
    assert_eq!(state.jump_delay, 9);
}

#[test]
fn releasing_jump_clears_the_delay() {
    let world = TestWorld::floor(4);
    let mut state = MovementState {
        jump_delay: 7,
        ..state_at(Vec3::new(0.5, 4.0, 0.5), true)
    };
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.jump_delay, 0);
}

#[test]
fn a_sprint_jump_pushes_along_the_yaw() {
    let world = TestWorld::floor(4);
    let mut state = MovementState {
        sprinting: true,
        ..state_at(Vec3::new(0.5, 4.0, 0.5), true)
    };
    let jump = with_flags(InputFlags {
        jump_held: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &jump, &world);
    assert!(close(state.position.z, 0.7));
}

#[test]
fn jump_boost_and_honey_scale_the_jump() {
    let mut world = TestWorld::floor(4);
    world.set(
        IVec3::new(0, 3, 0),
        BlockProperties {
            prevents_jumping: true,
            ..BlockProperties::with_friction(0.8)
        },
    );
    let mut state = MovementState {
        effects: crate::MovementEffects {
            jump_boost: Some(1),
            ..Default::default()
        },
        ..state_at(Vec3::new(0.5, 4.0, 0.5), true)
    };
    let jump = with_flags(InputFlags {
        jump_held: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &jump, &world);
    assert!(close(state.position.y, 4.0 + (0.42 + 0.2) * 0.6));
}

#[test]
fn the_move_vector_comes_from_buttons_and_sneaking_scales_it() {
    let parameters = profile::vanilla::parameters();
    let state = MovementState::default();
    let input = with_flags(InputFlags {
        up: true,
        left: true,
        ..InputFlags::default()
    });
    let vector = input::move_vector(&parameters, &state, &input);
    assert!(close(vector.length(), 1.0) && vector.x > 0.0 && vector.y > 0.0);

    let sneaking = MovementState {
        sneaking: true,
        ..MovementState::default()
    };
    assert!(close(input::move_vector(&parameters, &sneaking, &forward()).y, 0.3));
    let swimming = MovementState {
        sneaking: true,
        was_in_water: true,
        ..MovementState::default()
    };
    assert!(close(input::move_vector(&parameters, &swimming, &forward()).y, 1.0));

    let analog = MovementInput {
        analog_move_vector: Vec2::new(3.0, 4.0),
        ..MovementInput::default()
    };
    assert!(close(input::move_vector(&parameters, &state, &analog).length(), 1.0));
}

#[test]
fn sneaking_stops_at_a_ledge() {
    let mut world = TestWorld::default();
    world.set(IVec3::new(0, 3, 0), BlockProperties::with_friction(0.6));
    let mut state = MovementState {
        sneaking: true,
        ..state_at(Vec3::new(0.5, 4.0, 0.5), true)
    };
    let input = MovementInput {
        analog_move_vector: Vec2::new(0.0, 1.0),
        flags: InputFlags {
            sneaking: true,
            ..InputFlags::default()
        },
        ..MovementInput::default()
    };
    run(&mut state, &input, &world, 40);
    assert!(state.on_ground);
    assert!(state.position.z < 1.3, "{}", state.position);
}

#[test]
fn flying_with_sneak_held_neither_crouches_nor_stops_at_a_ledge() {
    let mut world = TestWorld::default();
    world.set(IVec3::new(0, 3, 0), BlockProperties::with_friction(0.6));
    let mut state = MovementState {
        flying: true,
        may_fly: true,
        creative: true,
        ..state_at(Vec3::new(0.5, 4.0, 0.5), true)
    };
    let input = MovementInput {
        analog_move_vector: Vec2::new(0.0, 1.0),
        flags: InputFlags {
            sneaking: true,
            sneak_down: true,
            descend: true,
            ..InputFlags::default()
        },
        ..MovementInput::default()
    };
    run(&mut state, &input, &world, 20);
    assert_eq!(state.pose, Pose::Standing);
    assert!(state.position.z > 1.3, "{}", state.position);
}

#[test]
fn water_is_sensed_one_tick_late() {
    let world = TestWorld::pool(10);
    let mut state = state_at(Vec3::new(0.5, 10.0, 0.5), false);
    state.velocity.y = -0.5;
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.travel, TravelType::Air);
    assert!(state.position.y < 10.0);
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.travel, TravelType::Water);
    assert!(state.was_in_water);
}

#[test]
fn the_water_box_ignores_the_bottom_four_tenths() {
    let world = TestWorld::pool(10);
    let mut state = state_at(Vec3::new(0.5, 9.6, 0.5), false);
    simulator().step(&mut state, &idle(), &world);
    assert!(!state.was_in_water);
    let mut state = state_at(Vec3::new(0.5, 9.59, 0.5), false);
    simulator().step(&mut state, &idle(), &world);
    assert!(state.was_in_water);
}

#[test]
fn a_floating_player_sinks_to_the_water_terminal_speed() {
    let world = TestWorld::pool(60);
    let mut state = state_at(Vec3::new(0.5, 40.0, 0.5), false);
    run(&mut state, &idle(), &world, 60);
    assert_eq!(state.medium(), MovementMedium::Water);
    assert!(close(state.velocity.y, -0.025), "{}", state.velocity.y);
}

#[test]
fn holding_jump_in_water_rises() {
    let world = TestWorld::pool(60);
    let mut state = state_at(Vec3::new(0.5, 40.0, 0.5), false);
    let jump = with_flags(InputFlags {
        jump_held: true,
        ..InputFlags::default()
    });
    run(&mut state, &jump, &world, 60);
    assert!(close(state.velocity.y, 0.135), "{}", state.velocity.y);
}

#[test]
fn a_swimmer_has_no_gravity_and_follows_the_look_direction() {
    let world = TestWorld::pool(60);
    let mut state = MovementState {
        swimming: true,
        sprinting: true,
        was_in_water: true,
        rotation: Vec2::new(30.0, 0.0),
        ..state_at(Vec3::new(0.5, 40.0, 0.5), false)
    };
    let input = MovementInput {
        rotation: Vec2::new(30.0, 0.0),
        ..MovementInput::default()
    };
    run(&mut state, &input, &world, 200);
    assert_eq!(state.pose, Pose::Compact);
    let look = -(30.0f32.to_radians().sin());
    let terminal = 0.085 * look * 0.8 / (1.0 - 0.8 * (1.0 - 0.085));
    assert!((state.velocity.y - terminal).abs() < 1e-3, "{} vs {}", state.velocity.y, terminal);
}

#[test]
fn the_move_vector_keeps_the_sneak_scale_on_the_tick_sneaking_stops() {
    let world = TestWorld::floor(1);
    let mut state = MovementState {
        sneaking: true,
        ..state_at(Vec3::new(0.5, 1.0, 0.5), true)
    };
    let input = MovementInput {
        analog_move_vector: Vec2::new(0.0, 1.0),
        ..MovementInput::default()
    };
    let output = simulator().step(&mut state, &input, &world);
    assert!(!state.sneaking);
    assert!(close(output.phases.after_pre_move.z, 0.3 * 0.98 * 0.1), "{}", output.phases.after_pre_move.z);
    let output = simulator().step(&mut state, &input, &world);
    assert!(output.phases.after_pre_move.z > 0.098, "{}", output.phases.after_pre_move.z);
}

#[test]
fn a_swimmer_holding_jump_rises_regardless_of_the_look_direction() {
    let world = TestWorld::pool(60);
    let mut state = MovementState {
        swimming: true,
        sprinting: true,
        was_in_water: true,
        rotation: Vec2::new(30.0, 0.0),
        ..state_at(Vec3::new(0.5, 30.0, 0.5), false)
    };
    let input = MovementInput {
        rotation: Vec2::new(30.0, 0.0),
        flags: InputFlags {
            jump_held: true,
            ..InputFlags::default()
        },
        ..MovementInput::default()
    };
    run(&mut state, &input, &world, 60);
    assert!(close(state.velocity.y, 0.16), "{}", state.velocity.y);
}

#[test]
fn a_swimmer_looking_up_with_a_dry_head_stops_rising() {
    let mut world = TestWorld::pool(10);
    world.fill(IVec3::new(-8, 10, -8), IVec3::new(8, 12, 8), BlockProperties::AIR);
    let body = profile::vanilla::parameters().body;
    let mut state = MovementState {
        swimming: true,
        pose: Pose::Compact,
        dimensions: body.dimensions(Pose::Compact),
        rotation: Vec2::new(-30.0, 0.0),
        ..state_at(Vec3::new(0.5, 9.65, 0.5), false)
    };
    let input = MovementInput {
        rotation: Vec2::new(-30.0, 0.0),
        ..MovementInput::default()
    };
    simulator().step(&mut state, &input, &world);
    assert!(state.was_in_water && !state.head_in_water);
    assert_eq!(state.velocity.y, 0.0);
}

#[test]
fn head_in_water_uses_the_liquid_surface() {
    let mut world = TestWorld::pool(10);
    world.fill(IVec3::new(-8, 9, -8), IVec3::new(8, 9, 8), TestWorld::water(3));
    let surface = 10.0 - 3.0 / 9.0;
    let mut below = state_at(Vec3::new(0.5, surface - 1.62001 - 0.01, 0.5), false);
    simulator().step(&mut below, &idle(), &world);
    assert!(below.head_in_water);
    let mut above = state_at(Vec3::new(0.5, surface - 1.62001 + 0.01, 0.5), false);
    simulator().step(&mut above, &idle(), &world);
    assert!(!above.head_in_water);
}

#[test]
fn flowing_water_pushes_the_player() {
    let mut world = TestWorld::floor(1);
    for x in -8..=8 {
        let depth = (x + 4).clamp(0, 7) as u8;
        world.fill(IVec3::new(x, 1, -8), IVec3::new(x, 1, 8), TestWorld::water(depth));
    }
    let mut state = state_at(Vec3::new(0.5, 1.0, 0.5), true);
    simulator().step(&mut state, &idle(), &world);
    assert!(state.velocity.x > 0.0, "{}", state.velocity);
}

#[test]
fn climbing_out_of_water_hops_onto_the_ledge() {
    let mut world = TestWorld::pool(10);
    world.fill(IVec3::new(1, 1, -8), IVec3::new(8, 9, 8), BlockProperties::with_friction(0.6));
    let mut state = MovementState {
        rotation: Vec2::new(0.0, -90.0),
        ..state_at(Vec3::new(0.69, 9.5, 0.5), false)
    };
    let input = MovementInput {
        analog_move_vector: Vec2::new(0.0, 1.0),
        rotation: Vec2::new(0.0, -90.0),
        ..MovementInput::default()
    };
    run(&mut state, &input, &world, 1);
    assert!(state.horizontal_collision);
    assert_eq!(state.velocity.y, 0.3);
}

#[test]
fn flying_drags_vertically_and_has_no_gravity() {
    let world = TestWorld::default();
    let mut state = MovementState {
        flying: true,
        may_fly: true,
        ..state_at(Vec3::new(0.5, 50.0, 0.5), false)
    };
    let ascend = with_flags(InputFlags {
        ascend: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &ascend, &world);
    assert!(close(state.position.y, 50.15));
    assert!(close(state.velocity.y, 0.15 * 0.6));
    state.velocity.y = 0.0;
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.velocity.y, 0.0);
}

#[test]
fn the_tick_that_starts_flight_is_simulated_flying() {
    let world = TestWorld::default();
    let mut state = MovementState {
        may_fly: true,
        ..state_at(Vec3::new(0.5, 50.0, 0.5), false)
    };
    let takeoff = with_flags(InputFlags {
        start_flying: true,
        ascend: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &takeoff, &world);
    assert_eq!(state.travel, TravelType::Flying);
    assert!(close(state.position.y, 50.15));
    assert!(close(state.velocity.y, 0.15 * 0.6));
}

#[test]
fn the_tick_that_stops_flight_is_simulated_falling() {
    let world = TestWorld::default();
    let mut state = MovementState {
        flying: true,
        may_fly: true,
        ..state_at(Vec3::new(0.5, 50.0, 0.5), false)
    };
    let landing = with_flags(InputFlags {
        stop_flying: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &landing, &world);
    assert_eq!(state.travel, TravelType::Air);
    assert!(state.velocity.y < 0.0);
}

#[test]
fn a_flying_player_on_the_ground_does_not_jump() {
    let world = TestWorld::floor(0);
    let mut state = MovementState {
        flying: true,
        may_fly: true,
        jump_delay: 5,
        ..state_at(Vec3::new(0.5, 0.0, 0.5), true)
    };
    let ascend = with_flags(InputFlags {
        ascend: true,
        jump_held: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &ascend, &world);
    assert!(close(state.position.y, 0.15));
    assert_eq!(state.jump_delay, 0);
}

#[test]
fn idle_creative_flight_uses_the_friction_override() {
    let world = TestWorld::default();
    let mut state = MovementState {
        flying: true,
        may_fly: true,
        creative: true,
        velocity: Vec3::new(1.0, 1.0, 0.0),
        ..state_at(Vec3::new(0.5, 50.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.velocity.x, 0.91 * 0.375));
    assert!(close(state.velocity.y, 0.375 * 0.6));
}

#[test]
fn gliding_level_converts_height_to_speed() {
    let world = TestWorld::default();
    let mut state = MovementState {
        gliding: true,
        velocity: Vec3::new(0.0, 0.0, 1.0),
        ..state_at(Vec3::new(0.5, 200.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.travel, TravelType::Glide);
    assert_eq!(state.pose, Pose::Compact);
    let vy = -0.08 + 0.06;
    let k = vy * -0.1;
    let vz = 1.0 + k;
    assert!((state.velocity.y - (vy + k) * 0.98).abs() < 1e-3, "{}", state.velocity);
    assert!((state.velocity.z - (vz + (1.0 - vz) * 0.1) * 0.99).abs() < 1e-3, "{}", state.velocity);
}

#[test]
fn a_firework_boost_pulls_towards_the_look_direction() {
    let world = TestWorld::default();
    let mut state = MovementState {
        gliding: true,
        firework_boost_ticks: 1,
        ..state_at(Vec3::new(0.5, 200.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert!(state.velocity.z > 0.7, "{}", state.velocity);
    assert_eq!(state.firework_boost_ticks, 0);
}

#[test]
fn a_ladder_caps_the_descent_and_climbs_on_a_wall() {
    let mut world = TestWorld::floor(1);
    for y in 1..10 {
        world.set(
            IVec3::new(0, y, 0),
            BlockProperties {
                climbable: true,
                ..BlockProperties::AIR
            },
        );
        world.set(IVec3::new(0, y, 1), BlockProperties::with_friction(0.6));
    }
    let mut state = MovementState {
        velocity: Vec3::new(0.0, -1.0, 0.0),
        ..state_at(Vec3::new(0.5, 5.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.position.y, 4.8));

    let mut climber = state_at(Vec3::new(0.5, 1.0, 0.69), true);
    run(&mut climber, &forward(), &world, 3);
    assert!(climber.position.y > 1.3, "{}", climber.position);
}

#[test]
fn descending_through_an_ascendable_block_moves_down_at_a_steady_speed() {
    let mut world = TestWorld::floor(1);
    for y in 1..10 {
        world.set(IVec3::new(0, y, 0), scaffolding_properties());
    }
    let descend = with_flags(InputFlags {
        descend_through_blocks: true,
        ..InputFlags::default()
    });
    let mut state = MovementState {
        fall_distance: 3.0,
        ..state_at(Vec3::new(0.5, 5.0, 0.5), false)
    };
    simulator().step(&mut state, &descend, &world);
    assert!(close(state.position.y, 4.85), "{}", state.position);
    assert!(state.fall_distance < 1.0, "{}", state.fall_distance);
}

fn scaffolding_properties() -> BlockProperties {
    BlockProperties {
        ascendable: true,
        hoverable: true,
        is_air: false,
        ..BlockProperties::AIR
    }
}

fn descend_flags() -> MovementInput {
    with_flags(InputFlags {
        descend_through_blocks: true,
        ..InputFlags::default()
    })
}

#[test]
fn descent_needs_a_supported_scaffolding_row_below_the_feet() {
    let mut on_top = TestWorld::floor(1);
    on_top.set(IVec3::new(0, 1, 0), scaffolding_properties());
    let mut state = state_at(Vec3::new(0.5, 2.0, 0.5), true);
    simulator().step(&mut state, &descend_flags(), &on_top);
    assert!(state.position.y < 2.0, "{}", state.position);

    let mut unsupported = TestWorld::default();
    unsupported.set(IVec3::new(0, 1, 0), scaffolding_properties());
    let mut state = state_at(Vec3::new(0.5, 2.0, 0.5), false);
    simulator().step(&mut state, &descend_flags(), &unsupported);
    assert!(close(state.position.y, 2.0), "{}", state.position);
}

#[test]
fn merely_standing_inside_scaffolding_does_not_descend() {
    let mut world = TestWorld::floor(1);
    world.set(IVec3::new(0, 1, 0), scaffolding_properties());
    let mut state = state_at(Vec3::new(0.5, 1.0, 0.5), true);
    let mut ticks_inside = 0;
    for _ in 0..3 {
        simulator().step(&mut state, &descend_flags(), &world);
        if state.position.y >= 1.0 {
            ticks_inside += 1;
        }
    }
    assert_eq!(ticks_inside, 3, "{}", state.position);
}

#[test]
fn jumping_in_unsupported_scaffolding_climbs_even_while_sneaking() {
    let mut world = TestWorld::default();
    world.set(IVec3::new(0, 5, 0), scaffolding_properties());
    let input = with_flags(InputFlags {
        jumping: true,
        jump_held: true,
        sneaking: true,
        sneak_down: true,
        ..InputFlags::default()
    });
    let mut state = state_at(Vec3::new(0.5, 5.0, 0.5), false);
    simulator().step(&mut state, &input, &world);
    assert!(state.position.y > 5.0, "{}", state.position);
}

#[test]
fn slime_bounces_and_bed_bounces_less() {
    for (bounciness, expected) in [(1.0f32, 1.0f32), (0.75, 0.75)] {
        let mut world = TestWorld::floor(4);
        world.set(
            IVec3::new(0, 3, 0),
            BlockProperties {
                bounciness,
                ..BlockProperties::with_friction(0.6)
            },
        );
        let mut state = MovementState {
            velocity: Vec3::new(0.0, -0.5, 0.0),
            ..state_at(Vec3::new(0.5, 4.2, 0.5), false)
        };
        simulator().step(&mut state, &idle(), &world);
        assert_eq!(state.position.y, 4.0);
        let speed = 0.5f32;
        let time = (speed - (speed * speed + 2.0 * 0.08 * speed).sqrt()).abs() / 0.08;
        let after = (0.5 * expected - (1.0 - time) * 0.08) * 0.98;
        assert!(close(state.velocity.y, after), "{} vs {}", state.velocity.y, after);
    }
}

#[test]
fn sneaking_skips_the_bounce() {
    let mut world = TestWorld::floor(4);
    world.set(
        IVec3::new(0, 3, 0),
        BlockProperties {
            bounciness: 1.0,
            ..BlockProperties::with_friction(0.6)
        },
    );
    let mut state = MovementState {
        sneaking: true,
        velocity: Vec3::new(0.0, -0.5, 0.0),
        ..state_at(Vec3::new(0.5, 4.2, 0.5), false)
    };
    let sneak = with_flags(InputFlags {
        sneaking: true,
        ..InputFlags::default()
    });
    simulator().step(&mut state, &sneak, &world);
    assert!(state.velocity.y < 0.0);
}

#[test]
fn a_cobweb_scales_the_next_move_and_stops_the_player() {
    let mut world = TestWorld::floor(4);
    world.set(
        IVec3::new(0, 4, 0),
        BlockProperties {
            slowdown: Some(Vec3::new(0.25, 0.05, 0.25)),
            ..BlockProperties::AIR
        },
    );
    let mut state = state_at(Vec3::new(0.5, 4.0, 0.5), true);
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.slowdown, Vec3::new(0.25, 0.05, 0.25));
    state.velocity = Vec3::new(1.0, 0.0, 0.0);
    let start = state.position.x;
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.position.x - start, 0.25));
    assert_eq!(state.velocity.x, 0.0);
}

#[test]
fn a_bubble_column_pushes_up_to_its_limit() {
    let mut world = TestWorld::pool(20);
    world.fill(
        IVec3::new(0, 1, 0),
        IVec3::new(0, 19, 0),
        BlockProperties {
            bubble_column: Some(BubbleColumn { drag_down: false }),
            ..TestWorld::water(0)
        },
    );
    let mut state = state_at(Vec3::new(0.5, 5.0, 0.5), false);
    run(&mut state, &idle(), &world, 2);
    assert!(state.velocity.y > 0.0);
}

#[test]
fn levitation_rises_without_gravity() {
    let world = TestWorld::default();
    let mut state = MovementState {
        effects: crate::MovementEffects {
            levitation: Some(0),
            ..Default::default()
        },
        ..state_at(Vec3::new(0.5, 50.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.velocity.y, 0.01 * 0.98));
}

#[test]
fn a_velocity_set_before_the_step_is_the_one_it_starts_from() {
    let world = TestWorld::default();
    let mut state = state_at(Vec3::new(0.5, 50.0, 0.5), false);
    state.velocity = Vec3::new(0.4, 0.4, 0.0);
    simulator().step(&mut state, &idle(), &world);
    assert!(close(state.position.x, 0.9));
}

#[test]
fn no_clip_passes_through_blocks() {
    let world = TestWorld::floor(10);
    let mut state = MovementState {
        no_clip: true,
        flying: true,
        may_fly: true,
        velocity: Vec3::new(0.0, -1.0, 0.0),
        ..state_at(Vec3::new(0.5, 5.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.position.y, 4.0);
    assert_eq!(state.medium(), MovementMedium::NoClip);
}

#[test]
fn the_eye_stays_above_the_feet_in_every_pose() {
    let body = profile::vanilla::parameters().body;
    for pose in [Pose::Standing, Pose::Sneaking, Pose::Compact] {
        assert_eq!(body.dimensions(pose).eye_height, 1.62001);
    }
    assert_eq!(body.dimensions(Pose::Sneaking).height, 1.49);
    assert_eq!(body.dimensions(Pose::Compact).height, 0.6);
    assert!(close(body.dimensions(Pose::Compact).breathing_height, 0.4));
}

fn mob_at(position: Vec3, speed: f32) -> MovementState {
    MovementState {
        position,
        on_ground: true,
        driver: crate::state::Driver::Mob {
            speed,
            air_speed: profile::vanilla::MOB_AIR_SPEED,
        },
        ..MovementState::default()
    }
}

fn walk_mob(state: &mut MovementState, world: &TestWorld, speed: f32, ticks: usize) {
    let simulator = ParametricSimulator::new(profile::vanilla::mob_parameters());
    let mut control = MobControl::default();
    for _ in 0..ticks {
        control.local = Vec3::new(0.0, 0.0, speed);
        simulator.step_mob(state, &mut control, world);
    }
}

#[test]
fn a_mob_uses_its_speed_as_both_input_and_impulse_scale() {
    let world = TestWorld::floor(4);
    let mut state = mob_at(Vec3::new(0.5, 4.0, -7.5), 0.25);
    walk_mob(&mut state, &world, 0.25, 1);
    assert!(close(state.velocity.z, 0.98 * 0.25 * 0.25 * 0.546));
    walk_mob(&mut state, &world, 0.25, 40);
    assert!(close(state.velocity.z, 0.98 * 0.25 * 0.25 * 0.546 / (1.0 - 0.546)), "{}", state.velocity.z);
}

#[test]
fn an_airborne_mob_uses_its_air_speed() {
    let world = TestWorld::default();
    let mut state = mob_at(Vec3::new(0.5, 100.0, 0.5), 0.25);
    state.on_ground = false;
    walk_mob(&mut state, &world, 0.25, 1);
    assert!(close(state.velocity.z, 0.98 * 0.25 * 0.02 * 0.91));
}

#[test]
fn a_mob_sinks_faster_than_a_player_in_water() {
    let world = TestWorld::pool(20);
    let mut state = mob_at(Vec3::new(0.5, 18.0, 0.5), 0.25);
    state.on_ground = false;
    walk_mob(&mut state, &world, 0.0, 50);
    assert!(close(state.velocity.y, -0.1), "{}", state.velocity.y);
}

#[test]
fn a_jumping_mob_leaves_the_ground_with_its_jump_strength() {
    let world = TestWorld::floor(4);
    let mut state = mob_at(Vec3::new(0.5, 4.0, 0.5), 0.25);
    let simulator = ParametricSimulator::new(profile::vanilla::mob_parameters());
    let mut control = MobControl { local: Vec3::ZERO, jumping: true };
    simulator.step_mob(&mut state, &mut control, &world);
    assert!(close(state.position.y, 4.42));
}

#[test]
fn falling_against_the_side_of_honey_slides_slowly() {
    let mut world = TestWorld::default();
    let honey = IVec3::new(1, 4, 0);
    world.properties.insert(
        honey,
        BlockProperties {
            honey_slide: true,
            is_air: false,
            ..BlockProperties::AIR
        },
    );
    world.solid.insert(honey, (Vec3::new(1.0625, 4.0, 0.0625), Vec3::new(1.9375, 5.0, 0.9375)));
    let mut state = state_at(Vec3::new(0.76, 4.5, 0.5), false);
    state.velocity.y = -0.5;
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.velocity.y, -0.12);

    let mut centred = state_at(Vec3::new(0.5, 4.5, 0.5), false);
    centred.velocity.y = -0.5;
    simulator().step(&mut centred, &idle(), &world);
    assert!(centred.velocity.y < -0.12);
}

#[test]
fn falling_accumulates_distance_and_landing_reports_it() {
    let world = TestWorld::floor(4);
    let start = 14.0;
    let mut state = state_at(Vec3::new(0.5, start, 0.5), false);
    let mut landing = None;
    let mut airborne_drop = 0.0;
    for _ in 0..60 {
        let before = state.position.y;
        let output = simulator().step(&mut state, &idle(), &world);
        if output.landing.is_some() {
            landing = output.landing;
            break;
        }
        airborne_drop += before - state.position.y;
    }
    let landing = landing.expect("a landing");
    assert!(close(landing.distance, airborne_drop), "{} {}", landing.distance, airborne_drop);
    assert!(landing.distance < start - 4.0);
    assert_eq!(landing.block, Some(IVec3::new(0, 3, 0)));
    assert_eq!(state.fall_distance, 0.0);
}

#[test]
fn rising_resets_the_fall_distance() {
    let world = TestWorld::floor(4);
    let mut state = MovementState {
        fall_distance: 5.0,
        velocity: Vec3::new(0.0, 0.5, 0.0),
        ..state_at(Vec3::new(0.5, 10.0, 0.5), false)
    };
    simulator().step(&mut state, &idle(), &world);
    assert_eq!(state.fall_distance, 0.0);
}

#[test]
fn water_cancels_the_fall_distance() {
    let world = TestWorld::pool(4);
    let mut state = MovementState {
        fall_distance: 20.0,
        ..state_at(Vec3::new(0.5, 2.0, 0.5), false)
    };
    let output = simulator().step(&mut state, &idle(), &world);
    assert!(output.landing.is_none());
    assert!(state.fall_distance < 1.0);
}

#[test]
fn soul_speed_boots_boost_the_speed_attribute_only_while_moving_over_soul_blocks() {
    let mut world = TestWorld::floor(4);
    let soul = BlockProperties {
        soul_speed_surface: true,
        ..BlockProperties::with_friction(0.6)
    };
    world.fill(IVec3::new(-8, 3, -8), IVec3::new(8, 3, 0), soul);
    let mut state = MovementState {
        effects: crate::MovementEffects { soul_speed: 2, ..Default::default() },
        ..state_at(Vec3::new(0.5, 4.0, -7.5), true)
    };
    let output = simulator().step(&mut state, &idle(), &world);
    assert!(!output.soul_speed_used && state.soul_speed_boost.is_none());
    let output = simulator().step(&mut state, &forward(), &world);
    let boost = 0.03 * (1.0 + 2.0 * 0.35);
    assert!(output.soul_speed_used && state.soul_speed_boost.is_some_and(|value| close(value, boost)));
    assert!(close(simulator().reported_attributes(&state).speed, 0.1 + boost));
    state.position = Vec3::new(0.5, 4.0, 4.5);
    simulator().step(&mut state, &forward(), &world);
    assert_eq!(state.soul_speed_boost, None);
}

fn stair_facing_south() -> [(Vec3, Vec3); 2] {
    [(Vec3::ZERO, Vec3::new(1.0, 0.5, 1.0)), (Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 1.0, 1.0))]
}

#[test]
fn a_player_walks_up_a_stair_made_of_two_volumes() {
    let mut world = TestWorld::floor(4);
    world.set_shape(IVec3::new(0, 4, 0), &stair_facing_south());
    world.set(IVec3::new(0, 4, 1), BlockProperties::with_friction(0.6));
    let mut state = state_at(Vec3::new(0.5, 4.0, -1.5), true);
    run(&mut state, &forward(), &world, 16);
    assert!(state.position.z > 1.5, "{}", state.position);
    assert!(state.on_ground);
    assert_eq!(state.position.y, 5.0);
}

#[test]
fn a_player_walks_up_consecutive_stairs() {
    let mut world = TestWorld::floor(4);
    world.set_shape(IVec3::new(0, 4, 0), &stair_facing_south());
    world.set(IVec3::new(0, 4, 1), BlockProperties::with_friction(0.6));
    world.set_shape(IVec3::new(0, 5, 1), &stair_facing_south());
    world.fill(IVec3::new(0, 4, 2), IVec3::new(0, 5, 2), BlockProperties::with_friction(0.6));
    world.fill(IVec3::new(-2, 4, 4), IVec3::new(2, 8, 4), BlockProperties::with_friction(0.6));
    let mut state = state_at(Vec3::new(0.5, 4.0, -1.5), true);
    let mut highest = state.position.y;
    for _ in 0..60 {
        simulator().step(&mut state, &forward(), &world);
        highest = highest.max(state.position.y);
    }
    assert!(highest >= 6.0, "{highest}");
}
