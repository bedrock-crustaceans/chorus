use super::common::occupies;
use crate::collision::Collision;
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementState};
use crate::world::CollisionWorld;
use glam::{IVec3, Vec3};

pub(super) fn apply_velocity_scale(world: &dyn CollisionWorld, position: Vec3, velocity: &mut Vec3) {
    let feet = position.floor().as_ivec3();
    let scale = [feet, feet + IVec3::Y].into_iter().map(|cell| world.properties(cell).velocity_scale).find(|scale| *scale != Vec3::ONE);
    if let Some(scale) = scale {
        *velocity *= scale;
    }
}

pub(super) fn apply_climb(parameters: &MovementParameters, world: &dyn CollisionWorld, state: &MovementState, input: &MovementInput, velocity: &mut Vec3) {
    if !occupies(world, state.position, |properties| properties.climbable) {
        return;
    }
    let climb_speed = parameters.terrain.climb_speed;
    velocity.y = velocity.y.max(-climb_speed);
    if input.flags.jump_held || state.horizontal_collision {
        velocity.y = climb_speed;
    }
    if state.sneaking && velocity.y < 0.0 {
        velocity.y = 0.0;
    }
}

pub(super) fn bounce(world: &dyn CollisionWorld, collision: &Collision, landing_velocity: f32, velocity: &mut Vec3) {
    if !collision.vertical_collision || landing_velocity >= 0.0 {
        return;
    }
    let below = (collision.position - Vec3::new(0.0, 0.01, 0.0)).floor().as_ivec3();
    let bounciness = world.properties(below).bounciness;
    if bounciness > 0.0 {
        velocity.y = -landing_velocity * bounciness;
        if bounciness < 1.0 {
            velocity.y = velocity.y.min(1.0);
        }
    }
}
