use super::common::{commit, move_relative, sweep};
use crate::parameters::MovementParameters;
use crate::state::{MovementInput, MovementMedium, MovementOutput, MovementState};
use crate::world::CollisionWorld;
use glam::Vec3;

pub(super) fn step_water(parameters: &MovementParameters, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
    let fluid = &parameters.fluid;
    let mut velocity = state.velocity;
    move_relative(&mut velocity, input.move_vector * parameters.impulse_scale, input.rotation.y, state.attributes.underwater_speed);
    if state.swimming {
        swim_control(parameters, &mut velocity, input);
    } else if input.flags.jump_held {
        velocity.y += fluid.swim_up_speed;
    }
    if input.flags.descend || input.flags.descend_slow {
        velocity.y -= fluid.sink_speed;
    }
    velocity.y -= fluid.water_gravity;

    let collision = sweep(parameters, state, world, velocity, false);
    let horizontal_drag = if state.sprinting { fluid.sprint_drag } else { fluid.water_drag };
    let mut velocity = collision.velocity;
    velocity.x *= horizontal_drag;
    velocity.z *= horizontal_drag;
    velocity.y *= fluid.water_drag;
    commit(state, input, &collision, velocity, MovementMedium::Water)
}

pub(super) fn step_lava(parameters: &MovementParameters, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
    let fluid = &parameters.fluid;
    let mut velocity = state.velocity;
    move_relative(&mut velocity, input.move_vector * parameters.impulse_scale, input.rotation.y, state.attributes.lava_speed);
    velocity.y = velocity.y.max(fluid.lava_buoyancy);

    let collision = sweep(parameters, state, world, velocity, false);
    commit(state, input, &collision, collision.velocity * fluid.lava_drag, MovementMedium::Lava)
}

fn swim_control(parameters: &MovementParameters, velocity: &mut Vec3, input: &MovementInput) {
    let fluid = &parameters.fluid;
    let look_y = -input.rotation.x.to_radians().sin();
    if look_y > 0.0 && !input.flags.jump_held {
        velocity.y = 0.0;
        return;
    }
    let factor = if look_y < fluid.dive_pitch_threshold { fluid.dive_factor } else { fluid.swim_factor };
    velocity.y += (look_y - velocity.y) * factor;
}
