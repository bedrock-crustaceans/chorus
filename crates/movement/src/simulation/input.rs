use super::sensing::Sensing;
use super::terrain;
use crate::parameters::MovementParameters;
use crate::state::{Driver, InputFlags, MovementInput, MovementState};
use crate::trig::{DEGREES_TO_RADIANS, table_cos, table_sin};
use crate::world::CollisionWorld;
use glam::{Vec2, Vec3};

pub(super) fn move_vector(parameters: &MovementParameters, state: &MovementState, input: &MovementInput) -> Vec2 {
    let dead_zone = parameters.input.analog_dead_zone;
    let analog = input.analog_move_vector;
    let mut vector = if analog.length() < dead_zone {
        Vec2::ZERO
    } else if analog.length_squared() > 1.0 {
        analog.normalize()
    } else {
        analog
    };
    if vector == Vec2::ZERO {
        vector = button_vector(&input.flags, dead_zone);
    }
    let flags = &input.flags;
    if flags.sneak_down || flags.descend_block || state.sneaking || (state.crawling && !state.flying) {
        let factor = if state.flying || state.swimming || state.was_in_water {
            1.0
        } else {
            parameters.input.sneak_factor
        };
        vector *= factor;
    }
    if let Some(factor) = state.effects.item_use_slowdown {
        vector *= factor * factor;
    }
    vector
}

fn button_vector(flags: &InputFlags, dead_zone: f32) -> Vec2 {
    let terms = [
        (flags.up, Vec2::new(0.0, 1.0)),
        (flags.down, Vec2::new(0.0, -1.0)),
        (flags.left, Vec2::new(1.0, 0.0)),
        (flags.right, Vec2::new(-1.0, 0.0)),
        (flags.up_left, Vec2::new(1.0, 1.0)),
        (flags.up_right, Vec2::new(-1.0, 1.0)),
        (flags.down_left, Vec2::new(1.0, -1.0)),
        (flags.down_right, Vec2::new(-1.0, -1.0)),
    ];
    let sum = terms.into_iter().filter(|(held, _)| *held).fold(Vec2::ZERO, |sum, (_, term)| sum + term);
    let length = sum.length();
    if length < dead_zone { Vec2::ZERO } else { sum / length }
}

pub(super) fn vertical_fly_control(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags, vector: Vec2) -> Option<f32> {
    if !state.flying {
        return None;
    }
    let flight = &parameters.flight;
    let vertical_input = flags.ascend || flags.ascend_slow || flags.descend || flags.descend_slow;
    let idle = vector.x.abs().max(vector.y.abs()) < flight.idle_threshold;
    let mut friction_override = None;
    if idle {
        friction_override = Some(if state.creative { flight.creative_idle_friction } else { flight.idle_friction });
        if state.creative && !vertical_input {
            state.velocity.y *= flight.creative_idle_friction;
        }
    }
    if flags.ascend && flags.descend {
        state.velocity.y = 0.0;
    } else {
        let mut gain = 0.0;
        if flags.ascend {
            gain += flight.up_gain;
        }
        if flags.ascend_slow {
            gain += flight.up_slow_gain;
        }
        if flags.descend {
            gain -= flight.down_gain;
        }
        if flags.descend_slow {
            gain -= flight.down_slow_gain;
        }
        state.velocity.y += gain * state.vertical_fly_speed;
    }
    friction_override
}

pub(super) fn water_sink(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags) {
    if state.was_in_water && (flags.descend || flags.descend_slow) && !state.flying {
        state.velocity.y -= parameters.fluid.sink_speed;
    }
}

pub(super) fn glide_input(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags) {
    if !state.gliding {
        state.glide_ticks = 0;
        return;
    }
    let glide = &parameters.glide;
    if flags.jump_held && state.creative && state.glide_ticks > glide.creative_boost_ticks {
        state.velocity.y += glide.creative_boost;
    }
    state.glide_ticks += 1;
}

pub(super) fn jump(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags, sensing: Sensing, world: &dyn CollisionWorld) {
    if state.jump_delay > 0 {
        state.jump_delay -= 1;
    }
    if flags.jump_held && !state.flying {
        mob_jump(parameters, state, flags, sensing, world);
    } else {
        state.jump_delay = 0;
    }
}

fn mob_jump(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags, sensing: Sensing, world: &dyn CollisionWorld) {
    let jump = &parameters.jump;
    if state.swimming && !state.head_in_water && state.was_in_water {
        state.velocity.y = 0.0;
        return;
    }
    if terrain::in_ascendable(state, world) && !terrain::descends_through_blocks(state, flags, world) {
        state.velocity.y = jump.scaffolding_speed;
        state.jump_delay = jump.delay;
        return;
    }
    if state.driver == Driver::Player && terrain::can_auto_climb(state, world) {
        state.velocity.y = jump.ladder_speed;
        return;
    }
    if state.was_in_water || sensing.in_lava {
        state.velocity.y += jump.liquid_impulse;
    } else if state.on_ground && state.jump_delay == 0 {
        jump_from_ground(parameters, state, world);
        state.jump_delay = jump.delay;
    }
}

fn jump_from_ground(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld) {
    let jump = &parameters.jump;
    let boost = state.effects.jump_boost.map_or(0.0, |amplifier| jump.boost_per_level * (amplifier as f32 + 1.0));
    let factor = if terrain::jump_prevented(state, world) { jump.prevented_factor } else { 1.0 };
    state.velocity.y = state.velocity.y.max((state.attributes.jump_strength + boost) * factor);
    if state.sprinting {
        let yaw = state.rotation.y * DEGREES_TO_RADIANS;
        state.velocity.x -= table_sin(yaw) * jump.sprint_impulse;
        state.velocity.z += table_cos(yaw) * jump.sprint_impulse;
    }
}

pub(super) fn view_vector(rotation: Vec2) -> Vec3 {
    let yaw = -rotation.y * DEGREES_TO_RADIANS - std::f32::consts::PI;
    let pitch = -rotation.x * DEGREES_TO_RADIANS;
    let horizontal = -table_cos(pitch);
    Vec3::new(table_sin(yaw) * horizontal, table_sin(pitch), table_cos(yaw) * horizontal)
}

pub(super) fn swim_control(parameters: &MovementParameters, state: &mut MovementState, flags: &InputFlags) {
    if !state.swimming || !state.was_in_water || flags.jump_held {
        return;
    }
    let fluid = &parameters.fluid;
    let look_y = view_vector(state.rotation).y;
    let factor = if state.flying {
        fluid.swim_flying_factor
    } else if look_y < fluid.swim_dive_threshold {
        fluid.swim_dive_factor
    } else {
        fluid.swim_factor
    };
    if look_y > 0.0 && !state.head_in_water {
        if state.flying && flags.descend_slow {
            state.velocity.y += (look_y - state.velocity.y) * factor;
        } else {
            state.velocity.y = 0.0;
        }
        return;
    }
    state.velocity.y += (look_y - state.velocity.y) * factor;
}
