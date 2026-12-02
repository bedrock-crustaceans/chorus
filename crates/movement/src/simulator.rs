use crate::state::{MovementAttributes, MovementInput, MovementOutput, MovementState};
use crate::world::CollisionWorld;

pub trait MovementSimulator: Send + Sync {
    fn step(&self, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput;

    fn resynced(&self, _state: &mut MovementState) {}

    fn reported_attributes(&self, state: &MovementState) -> MovementAttributes {
        state.attributes
    }
}
