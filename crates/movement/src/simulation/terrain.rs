use crate::parameters::MovementParameters;
use crate::state::{Driver, InputFlags, MovementState};
use crate::world::{BlockProperties, CollisionWorld, Fluid};
use glam::{IVec3, Vec3};

fn column(state: &MovementState, y: f32) -> IVec3 {
    IVec3::new(state.position.x.floor() as i32, y.floor() as i32, state.position.z.floor() as i32)
}

pub(super) fn feet_block(state: &MovementState) -> IVec3 {
    column(state, state.position.y)
}

pub(super) fn friction_block(parameters: &MovementParameters, state: &MovementState) -> IVec3 {
    column(state, state.position.y - parameters.ground.friction_probe_depth)
}

pub(super) fn update_soul_speed(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld, moved: Vec3) -> bool {
    let ground = &parameters.ground;
    if moved.length_squared() <= ground.moving_threshold_sq {
        return false;
    }
    let properties = world.properties(column(state, state.position.y - ground.soul_speed_probe_depth));
    if properties.is_air {
        return false;
    }
    let level = state.effects.soul_speed;
    state.soul_speed_boost = (level > 0 && properties.soul_speed_surface).then_some(ground.soul_speed_boost * (1.0 + level as f32 * ground.soul_speed_per_level));
    state.soul_speed_boost.is_some()
}

pub(super) fn can_auto_climb(state: &MovementState, world: &dyn CollisionWorld) -> bool {
    let properties = world.properties(feet_block(state));
    properties.climbable || (properties.powder_snow && state.effects.walks_on_powder_snow)
}

pub(super) fn on_hoverable(state: &MovementState, world: &dyn CollisionWorld) -> bool {
    world.properties(feet_block(state)).hoverable
}

fn ascendable_in_row(state: &MovementState, world: &dyn CollisionWorld, row: i32, supported: bool) -> bool {
    let (from, to) = state.aabb().block_range();
    (from.z..=to.z).any(|z| {
        (from.x..=to.x).any(|x| {
            let cell = IVec3::new(x, row, z);
            let below = world.properties(cell - IVec3::Y);
            world.properties(cell).ascendable && (!supported || !below.is_air && below.fluid() != Some(Fluid::Water))
        })
    })
}

pub(super) fn in_ascendable(state: &MovementState, world: &dyn CollisionWorld) -> bool {
    ascendable_in_row(state, world, state.position.y.floor() as i32, false)
}

pub(super) fn over_descendable(state: &MovementState, world: &dyn CollisionWorld) -> bool {
    state.driver == Driver::Player && ascendable_in_row(state, world, (state.position.y - 1.0).floor() as i32, true)
}

pub(super) fn descends_through_blocks(state: &MovementState, flags: &InputFlags, world: &dyn CollisionWorld) -> bool {
    flags.descend_through_blocks && over_descendable(state, world)
}

pub(super) fn jump_prevented(state: &MovementState, world: &dyn CollisionWorld) -> bool {
    let block = feet_block(state);
    let properties = world.properties(block);
    if properties.prevents_jumping {
        return true;
    }
    if state.position.y > block.y as f32 && !properties.carpet_like {
        return false;
    }
    world.properties(block - IVec3::Y).prevents_jumping
}

pub(super) fn ground_friction(parameters: &MovementParameters, state: &MovementState, world: &dyn CollisionWorld) -> f32 {
    let properties = world.properties(friction_block(parameters, state));
    if properties.is_air { parameters.ground.default_friction } else { properties.friction }
}

pub(super) fn ground_speed(parameters: &MovementParameters, state: &MovementState, world: &dyn CollisionWorld, speed: f32) -> f32 {
    let ground = &parameters.ground;
    let properties: BlockProperties = world.properties(friction_block(parameters, state));
    let factor = if properties.is_air {
        ground.reference_friction
    } else {
        let mut friction = properties.friction;
        if state.effects.soul_speed == 0 {
            friction *= properties.ground_speed_friction_scale;
        }
        let factor = friction * ground.drag;
        if factor == 0.0 { ground.reference_friction } else { factor }
    };
    let ratio = ground.reference_friction / factor;
    speed * (ratio * ratio * ratio)
}
