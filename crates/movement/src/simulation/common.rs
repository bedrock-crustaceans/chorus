use crate::collision::{self, Collision};
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementMedium, MovementOutput, MovementState};
use crate::world::{BlockProperties, CollisionWorld};
use glam::{IVec3, Vec2, Vec3};

pub(super) fn move_relative(velocity: &mut Vec3, impulse: Vec2, yaw: f32, speed: f32) {
    let force = impulse.x * impulse.x + impulse.y * impulse.y;
    if force < 1e-4 {
        return;
    }
    let scale = speed / force.sqrt().max(1.0);
    let strafe = impulse.x * scale;
    let forward = impulse.y * scale;
    let (sin, cos) = yaw.to_radians().sin_cos();
    velocity.x += strafe * cos - forward * sin;
    velocity.z += forward * cos + strafe * sin;
}

pub(super) fn block_friction(world: &dyn CollisionWorld, position: Vec3) -> f32 {
    let below = (position - Vec3::new(0.0, 0.01, 0.0)).floor().as_ivec3();
    world.properties(below).friction.clamp(1e-3, 1.0)
}

pub(super) fn occupies(world: &dyn CollisionWorld, position: Vec3, test: impl Fn(&BlockProperties) -> bool) -> bool {
    let feet = position.floor().as_ivec3();
    test(&world.properties(feet)) || test(&world.properties(feet + IVec3::Y))
}

pub(super) fn sweep(parameters: &MovementParameters, state: &MovementState, world: &dyn CollisionWorld, velocity: Vec3, on_ground: bool) -> Collision {
    collision::collide(world, state.dimensions.bounds(), parameters.step_height, state.position, velocity, on_ground)
}

pub(super) fn commit(state: &mut MovementState, input: &MovementInput, collision: &Collision, velocity: Vec3, medium: MovementMedium) -> MovementOutput {
    state.position = collision.position;
    state.velocity = velocity;
    state.on_ground = collision.on_ground;
    state.horizontal_collision = collision.horizontal_collision;
    state.rotation = input.rotation;

    MovementOutput {
        position: collision.position,
        velocity,
        rotation: input.rotation,
        on_ground: collision.on_ground,
        teleported: false,
        pose: state.pose,
        medium,
    }
}
