use crate::collision::fits;
use crate::parameters::MovementParameters;
use crate::pose::Pose;
use crate::state::MovementState;
use crate::world::{CollisionWorld, Fluid};

pub(super) fn update(parameters: &MovementParameters, state: &mut MovementState, world: &dyn CollisionWorld) {
    update_swimming(state, world);
    let pose = resolve(parameters, state, world);
    state.pose = pose;
    state.dimensions = parameters.body.dimensions(pose);
}

fn in_water(world: &dyn CollisionWorld, cell: glam::IVec3) -> bool {
    world.properties(cell).fluid == Some(Fluid::Water)
}

fn update_swimming(state: &mut MovementState, world: &dyn CollisionWorld) {
    if state.flying || state.gliding || state.no_clip {
        state.swimming = false;
        return;
    }
    if state.swimming {
        let feet_in_water = in_water(world, state.position.floor().as_ivec3());
        let head_in_water = in_water(world, state.eye_position().floor().as_ivec3());
        state.swimming = feet_in_water || head_in_water;
    }
}

fn resolve(parameters: &MovementParameters, state: &MovementState, world: &dyn CollisionWorld) -> Pose {
    let wanted = if state.gliding || state.swimming || state.crawling {
        Pose::Compact
    } else if state.sneaking {
        Pose::Sneaking
    } else {
        Pose::Standing
    };
    let bounds = parameters.body.dimensions(wanted).bounds();
    if wanted != Pose::Compact && !fits(world, bounds, state.position) { Pose::Compact } else { wanted }
}
