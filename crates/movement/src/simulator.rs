use crate::state::{MovementInput, MovementOutput, MovementState};
use crate::world::CollisionWorld;

pub trait MovementSimulator: Send + Sync {
    fn step(&self, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput;
}
