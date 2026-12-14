use super::input::view_vector;
use super::sensing::Sensing;
use super::terrain;
use crate::parameters::MovementParameters;
use crate::state::{Driver, InputFlags, MovementState, TravelType};
use crate::trig::{DEGREES_TO_RADIANS, table_cos, table_sin};
use crate::world::CollisionWorld;
use glam::Vec3;

pub(super) fn travel_type(state: &MovementState, sensing: Sensing) -> TravelType {
    if state.flying {
        TravelType::Flying
    } else if state.was_in_water {
        TravelType::Water
    } else if sensing.in_lava {
        TravelType::Lava
    } else if state.gliding {
        TravelType::Glide
    } else if state.on_ground {
        TravelType::Ground
    } else {
        TravelType::Air
    }
}

pub(super) fn attribute_speed(parameters: &MovementParameters, state: &MovementState) -> f32 {
    let ground = &parameters.ground;
    let mut speed = state.attributes.speed + state.soul_speed_boost.unwrap_or(0.0);
    if state.sprinting {
        speed *= 1.0 + ground.sprint_boost;
    }
    if let Some(amplifier) = state.effects.speed {
        speed *= 1.0 + ground.speed_effect * (amplifier as f32 + 1.0);
    }
    if let Some(amplifier) = state.effects.slowness {
        speed *= 1.0 + ground.slowness_effect * (amplifier as f32 + 1.0);
    }
    speed.max(0.0)
}

pub(super) fn speed(parameters: &MovementParameters, state: &MovementState, world: &dyn CollisionWorld) -> f32 {
    match state.travel {
        TravelType::Flying => state.fly_speed * if state.sprinting { parameters.flight.sprint_factor } else { 1.0 },
        TravelType::Water => water_speed(parameters, state),
        TravelType::Lava => state.attributes.lava_speed,
        TravelType::Ground => terrain::ground_speed(parameters, state, world, ground_base_speed(parameters, state)),
        TravelType::Air => match state.driver {
            Driver::Mob { air_speed, .. } => air_speed,
            Driver::Player => parameters.ground.air_speed * if state.sprinting { parameters.ground.air_sprint_factor } else { 1.0 },
        },
        TravelType::Glide => 0.0,
    }
}

fn ground_base_speed(parameters: &MovementParameters, state: &MovementState) -> f32 {
    match state.driver {
        Driver::Mob { speed, .. } => speed,
        Driver::Player => attribute_speed(parameters, state),
    }
}

fn depth_strider(parameters: &MovementParameters, state: &MovementState) -> f32 {
    let max = parameters.fluid.max_depth_strider;
    let mut level = state.effects.depth_strider.min(max) as f32;
    if !state.on_ground {
        level *= 0.5;
    }
    level / max as f32
}

fn water_speed(parameters: &MovementParameters, state: &MovementState) -> f32 {
    let speed = state.attributes.underwater_speed;
    let strider = depth_strider(parameters, state);
    if strider > 0.0 { speed + (attribute_speed(parameters, state) - speed) * strider } else { speed }
}

pub(super) fn water_drag(parameters: &MovementParameters, state: &MovementState) -> f32 {
    let fluid = &parameters.fluid;
    let drag = if state.sprinting { fluid.sprint_water_drag } else { fluid.water_drag };
    drag + (fluid.depth_strider_drag - drag) * depth_strider(parameters, state)
}

pub(super) fn move_relative(velocity: &mut Vec3, local: Vec3, yaw: f32, speed: f32) {
    let length_squared = local.x * local.x + local.y * local.y + local.z * local.z;
    if length_squared < 1e-4 {
        return;
    }
    let scale = speed / length_squared.sqrt().max(1.0);
    let (sin, cos) = (yaw * DEGREES_TO_RADIANS).sin_cos();
    velocity.x += local.x * scale * cos - local.z * scale * sin;
    velocity.y += local.y * scale;
    velocity.z += local.z * scale * cos + local.x * scale * sin;
}

pub(super) fn pre_move(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags, local: Vec3, world: &dyn CollisionWorld) -> f32 {
    let mut friction = 1.0;
    match state.travel {
        TravelType::Glide => glide(parameters, state),
        travel => {
            let speed = speed(parameters, state, world);
            let yaw = state.rotation.y;
            move_relative(&mut state.velocity, local, yaw, speed);
            if matches!(travel, TravelType::Ground | TravelType::Air | TravelType::Flying) && state.on_ground {
                friction = terrain::ground_friction(parameters, state, world);
            }
            if matches!(travel, TravelType::Ground | TravelType::Air) && terrain::can_auto_climb(state, world) {
                state.fall_distance = 0.0;
                state.velocity.y = state.velocity.y.max(-parameters.climb.max_descent);
                if flags.sneak_down && state.velocity.y < 0.0 && terrain::on_hoverable(state, world) {
                    state.velocity.y = 0.0;
                }
            }
            if terrain::descends_through_blocks(state, flags, world) {
                state.fall_distance = 0.0;
                state.velocity.y = -parameters.climb.scaffolding_descent;
            }
            if travel == TravelType::Flying && state.on_ground && state.velocity.y == 0.0 {
                state.velocity.y = f32::from_bits(1);
            }
        }
    }
    friction
}

fn glide(parameters: &MovementParameters, state: &mut MovementState) {
    let glide = &parameters.glide;
    let velocity = &mut state.velocity;
    if velocity.y > glide.fall_reset_threshold {
        state.fall_distance = 1.0;
    }
    let look = view_vector(state.rotation);
    let look_horizontal = (look.x * look.x + look.z * look.z).sqrt();
    let speed_horizontal = (velocity.x * velocity.x + velocity.z * velocity.z).sqrt();
    let pitch = state.rotation.x * DEGREES_TO_RADIANS;
    let pitch_cos = table_cos(pitch);
    let lift = pitch_cos * pitch_cos * (look.length() / glide.look_length_scale).min(1.0);
    let gravity = if state.effects.slow_falling { glide.slow_falling_gravity } else { glide.gravity };
    velocity.y += gravity * (glide.lift * lift - 1.0);
    if velocity.y < 0.0 && look_horizontal > 0.0 {
        let k = velocity.y * -glide.descent_conversion * lift;
        velocity.x += look.x * k / look_horizontal;
        velocity.y += k;
        velocity.z += look.z * k / look_horizontal;
    }
    if pitch < 0.0 {
        let k = speed_horizontal * -table_sin(pitch) * glide.climb_conversion;
        velocity.x -= look.x * k / look_horizontal;
        velocity.y += k * glide.climb_gain;
        velocity.z -= look.z * k / look_horizontal;
    }
    if look_horizontal > 0.0 {
        velocity.x += (look.x / look_horizontal * speed_horizontal - velocity.x) * glide.heading_alignment;
        velocity.z += (look.z / look_horizontal * speed_horizontal - velocity.z) * glide.heading_alignment;
    }
    if state.firework_boost_ticks > 0 {
        *velocity += look * glide.firework_push + (look * glide.firework_target - *velocity) * glide.firework_blend;
        state.firework_boost_ticks -= 1;
    }
    velocity.x *= glide.horizontal_drag;
    velocity.y *= glide.vertical_drag;
    velocity.z *= glide.horizontal_drag;
}
