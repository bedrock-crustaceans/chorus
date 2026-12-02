use crate::parameters::{BubbleColumnPush, MovementParameters};
use crate::state::MovementState;
use crate::world::CollisionWorld;
use glam::{IVec3, Vec3};

const INSIDE_INSET: f32 = 0.001;

pub(super) fn entity_inside(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld) {
    let blocks = &parameters.blocks;
    let aabb = state.aabb().shrink(Vec3::splat(INSIDE_INSET));
    let (from, to) = aabb.block_range();
    for y in from.y..=to.y {
        for z in from.z..=to.z {
            for x in from.x..=to.x {
                let block = IVec3::new(x, y, z);
                let properties = world.properties(block);
                if let Some(multiplier) = properties.slowdown {
                    merge_slowdown(&mut state.slowdown, multiplier);
                }
                if properties.honey_slide && !state.was_in_water && is_sliding(parameters, state, block) {
                    state.velocity.y = state.velocity.y.max(-blocks.honey_max_fall);
                    state.velocity.x *= blocks.honey_slide_factor;
                    state.velocity.z *= blocks.honey_slide_factor;
                }
                if let Some(column) = properties.bubble_column
                    && !state.flying
                {
                    let surface = world.properties(block + IVec3::Y).is_air;
                    let push = match (surface, column.drag_down) {
                        (true, true) => blocks.surface_drag_down,
                        (true, false) => blocks.surface_push_up,
                        (false, true) => blocks.inside_drag_down,
                        (false, false) => blocks.inside_push_up,
                    };
                    apply_push(&mut state.velocity.y, push);
                    state.fall_distance = 0.0;
                }
            }
        }
    }
    if state.effects.weaving && state.slowdown != Vec3::ZERO {
        state.slowdown = blocks.weaving_slowdown;
    }
}

fn merge_slowdown(current: &mut Vec3, multiplier: Vec3) {
    if current.abs().max_element() <= f32::EPSILON {
        *current = multiplier;
    } else {
        *current = current.min(multiplier);
    }
}

fn is_sliding(parameters: &MovementParameters, state: &MovementState, block: IVec3) -> bool {
    let blocks = &parameters.blocks;
    if state.position.y > block.y as f32 + blocks.honey_slide_height || state.velocity.y >= 0.0 {
        return false;
    }
    let reach = state.dimensions.half_width + blocks.honey_slide_side;
    let centre = block.as_vec3() + 0.5;
    (centre.x - state.position.x).abs() > reach || (centre.z - state.position.z).abs() > reach
}

fn apply_push(velocity: &mut f32, push: BubbleColumnPush) {
    *velocity = if push.step < 0.0 {
        (*velocity + push.step).max(push.limit)
    } else {
        (*velocity + push.step).min(push.limit)
    };
}

pub(super) fn stand_on(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld, standing_on: Option<IVec3>) {
    let blocks = &parameters.blocks;
    let Some(block) = standing_on else {
        return;
    };
    if !state.on_ground || state.sneaking || state.velocity.y >= blocks.stand_on_max_vertical || !world.properties(block).stand_on_slowdown {
        return;
    }
    let factor = blocks.stand_on_base + state.velocity.y.abs() * blocks.stand_on_scale;
    state.velocity.x *= factor;
    state.velocity.z *= factor;
}
