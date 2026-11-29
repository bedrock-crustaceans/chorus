mod common;
mod flight;
mod fluid;
mod glide;
mod ground;
mod posture;
mod terrain;

#[cfg(test)]
mod tests;

use crate::parameters::MovementParameters;
use crate::simulator::MovementSimulator;
use crate::state::{MovementInput, MovementOutput, MovementState};
use crate::world::{CollisionWorld, Fluid};
use common::occupies;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Medium {
    Glide,
    Water,
    Lava,
    Ground,
}

impl Medium {
    fn detect(state: &MovementState, world: &dyn CollisionWorld) -> Self {
        if state.flying || state.no_clip {
            Medium::Ground
        } else if occupies(world, state.position, |properties| properties.fluid == Some(Fluid::Water)) {
            Medium::Water
        } else if occupies(world, state.position, |properties| properties.fluid == Some(Fluid::Lava)) {
            Medium::Lava
        } else if state.gliding {
            Medium::Glide
        } else {
            Medium::Ground
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParametricSimulator {
    pub parameters: MovementParameters,
}

impl ParametricSimulator {
    pub fn new(parameters: MovementParameters) -> Self {
        Self { parameters }
    }

    pub fn vanilla() -> Self {
        Self::new(crate::profile::vanilla::parameters())
    }
}

impl MovementSimulator for ParametricSimulator {
    fn step(&self, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
        let parameters = &self.parameters;
        state.apply_flags(&input.flags);
        posture::update(parameters, state, world);
        match Medium::detect(state, world) {
            Medium::Glide => glide::step(parameters, state, input, world),
            Medium::Water => fluid::step_water(parameters, state, input, world),
            Medium::Lava => fluid::step_lava(parameters, state, input, world),
            Medium::Ground => ground::step(parameters, state, input, world),
        }
    }
}
