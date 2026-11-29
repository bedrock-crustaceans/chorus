use super::common::{commit, sweep};
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementMedium, MovementOutput, MovementState};
use crate::world::CollisionWorld;
use std::f32::consts::PI;

pub(super) fn step(parameters: &MovementParameters, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
    let glide = &parameters.glide;
    let pitch = input.rotation.x.to_radians();
    let yaw = input.rotation.y.to_radians();
    let (yaw_sin, yaw_cos) = (-yaw - PI).sin_cos();
    let (pitch_sin, pitch_cos) = pitch.sin_cos();

    let look_x = yaw_sin * -pitch_cos;
    let look_z = yaw_cos * -pitch_cos;

    let mut velocity = state.velocity;
    let horizontal_speed = (velocity.x * velocity.x + velocity.z * velocity.z).sqrt();
    let look_horizontal = pitch_cos;
    let squared_pitch_cos = pitch_cos * pitch_cos;

    velocity.y += -glide.gravity + squared_pitch_cos * glide.lift;
    if velocity.y < 0.0 && look_horizontal > 0.0 {
        let y_accel = velocity.y * -glide.descent_conversion * squared_pitch_cos;
        velocity.y += y_accel;
        velocity.x += look_x * y_accel / look_horizontal;
        velocity.z += look_z * y_accel / look_horizontal;
    }
    if pitch < 0.0 {
        let y_accel = horizontal_speed * -pitch_sin * glide.pitch_up_conversion;
        velocity.y += y_accel * glide.pitch_up_vertical_gain;
        velocity.x -= look_x * y_accel / look_horizontal;
        velocity.z -= look_z * y_accel / look_horizontal;
    }
    if look_horizontal > 0.0 {
        velocity.x += (look_x / look_horizontal * horizontal_speed - velocity.x) * glide.heading_alignment;
        velocity.z += (look_z / look_horizontal * horizontal_speed - velocity.z) * glide.heading_alignment;
    }
    velocity.x *= glide.horizontal_drag;
    velocity.y *= glide.vertical_drag;
    velocity.z *= glide.horizontal_drag;

    let collision = sweep(parameters, state, world, velocity, false);
    commit(state, input, &collision, collision.velocity, MovementMedium::Glide)
}
