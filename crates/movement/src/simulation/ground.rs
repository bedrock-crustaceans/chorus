use super::common::{block_friction, commit, move_relative, sweep};
use super::{flight, terrain};
use crate::collision::Collision;
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementMedium, MovementOutput, MovementState};
use crate::world::CollisionWorld;
use glam::{Vec2, Vec3};

pub(super) fn step(parameters: &MovementParameters, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
    let ground = &parameters.ground;
    let on_ground = state.on_ground && !state.flying;
    let horizontal_friction = if on_ground { ground.air_drag * block_friction(world, state.position) } else { ground.air_drag };
    let mut velocity = state.knockback.take().unwrap_or(state.velocity);

    if state.flying {
        flight::accelerate(parameters, state, input, &mut velocity);
    } else {
        walk(parameters, state, input, on_ground, horizontal_friction, &mut velocity);
        terrain::apply_velocity_scale(world, state.position, &mut velocity);
        terrain::apply_climb(parameters, world, state, input, &mut velocity);
    }

    let landing_velocity = velocity.y;
    let collision = if state.no_clip {
        Collision::unobstructed(state.position, velocity)
    } else {
        sweep(parameters, state, world, velocity, on_ground)
    };

    let mut velocity = collision.velocity;
    if state.flying {
        flight::damp(parameters, state, input, &mut velocity);
    } else {
        if !on_ground {
            terrain::bounce(world, &collision, landing_velocity, &mut velocity);
        }
        velocity.y = (velocity.y - ground.gravity) * ground.vertical_drag;
        velocity.x *= horizontal_friction;
        velocity.z *= horizontal_friction;
    }

    let medium = if state.no_clip {
        MovementMedium::NoClip
    } else if state.flying {
        MovementMedium::Flight
    } else {
        MovementMedium::Ground
    };
    commit(state, input, &collision, velocity, medium)
}

fn walk(parameters: &MovementParameters, state: &mut MovementState, input: &MovementInput, on_ground: bool, horizontal_friction: f32, velocity: &mut Vec3) {
    let ground = &parameters.ground;
    let speed = move_speed(parameters, state, horizontal_friction);
    let mut impulse = input.move_vector;
    if state.sneaking {
        impulse = impulse.clamp(Vec2::splat(-ground.sneak_impulse_cap), Vec2::splat(ground.sneak_impulse_cap));
    }
    move_relative(velocity, impulse * parameters.impulse_scale, input.rotation.y, speed);

    if input.flags.jumping && on_ground && state.jump_delay == 0 {
        velocity.y = velocity.y.max(state.attributes.jump_strength);
        state.jump_delay = ground.jump_delay;
        if state.sprinting {
            let yaw = input.rotation.y.to_radians();
            velocity.x -= yaw.sin() * ground.sprint_jump_impulse;
            velocity.z += yaw.cos() * ground.sprint_jump_impulse;
        }
    }
}

fn move_speed(parameters: &MovementParameters, state: &MovementState, horizontal_friction: f32) -> f32 {
    let ground = &parameters.ground;
    if !state.on_ground {
        return if state.sprinting { ground.sprint_air_speed } else { ground.air_speed };
    }
    let mut speed = state.attributes.speed;
    if state.sprinting {
        speed *= ground.sprint_multiplier;
    }
    speed * (ground.speed_scale / (horizontal_friction * horizontal_friction * horizontal_friction))
}
