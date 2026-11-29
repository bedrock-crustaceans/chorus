use super::common::move_relative;
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementState};
use glam::Vec3;

pub(super) fn accelerate(parameters: &MovementParameters, state: &MovementState, input: &MovementInput, velocity: &mut Vec3) {
    let flight = &parameters.flight;
    let speed = if state.sprinting { state.fly_speed * flight.sprint_factor } else { state.fly_speed };
    move_relative(velocity, input.move_vector * parameters.impulse_scale, input.rotation.y, speed);
    if input.flags.ascend && input.flags.descend {
        velocity.y = 0.0;
        return;
    }
    let mut gain = 0.0;
    if input.flags.ascend {
        gain += flight.up_gain;
    }
    if input.flags.ascend_slow {
        gain += flight.up_slow_gain;
    }
    if input.flags.descend {
        gain -= flight.down_gain;
    }
    if input.flags.descend_slow {
        gain -= flight.down_slow_gain;
    }
    let no_vertical_input = !input.flags.ascend && !input.flags.ascend_slow && !input.flags.descend && !input.flags.descend_slow;
    if state.creative && no_vertical_input && is_idle(parameters, input) {
        velocity.y *= flight.creative_friction;
    }
    velocity.y += gain * state.vertical_fly_speed;
}

pub(super) fn is_idle(parameters: &MovementParameters, input: &MovementInput) -> bool {
    input.move_vector.x.abs().max(input.move_vector.y.abs()) < parameters.flight.idle_threshold
}

pub(super) fn damp(parameters: &MovementParameters, state: &MovementState, input: &MovementInput, velocity: &mut Vec3) {
    let flight = &parameters.flight;
    let idle_friction = if state.creative { flight.creative_friction } else { flight.friction };
    let friction = parameters.ground.air_drag * if is_idle(parameters, input) { idle_friction } else { 1.0 };
    velocity.x *= friction;
    velocity.y *= flight.vertical_drag;
    velocity.z *= friction;
}
