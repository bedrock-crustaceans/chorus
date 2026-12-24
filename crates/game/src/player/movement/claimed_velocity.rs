use crate::movement::acceptance::ClientAcceptance;
use crate::movement::{CollisionWorld, MovementInput, MovementOutput, MovementSimulator, MovementState};
use glam::Vec3;

const NEGLIGIBLE_SPEED_SQ: f32 = 1e-8;

#[derive(Clone, Copy, Debug, Default)]
pub struct ClaimedVelocity {
    part: Vec3,
    total: Vec3,
}

impl ClaimedVelocity {
    fn within(&self, velocity: Vec3) -> Vec3 {
        Vec3::select(velocity.cmpeq(self.total), self.part, Vec3::ZERO)
    }

    pub fn forget_replaced(&mut self, velocity: Vec3) {
        self.part = self.within(velocity);
    }

    /// Repeats a step that started from `before` without the client's part, and returns the velocity that leaves.
    pub fn simulated_velocity(&mut self, mut before: MovementState, output: &MovementOutput, simulator: &dyn MovementSimulator, input: &MovementInput, world: &dyn CollisionWorld) -> Vec3 {
        if self.part.length_squared() <= NEGLIGIBLE_SPEED_SQ && output.accepted_offset == Vec3::ZERO {
            return output.velocity;
        }
        before.velocity -= self.part;
        before.acceptance = ClientAcceptance {
            cooldown: 1,
            ..ClientAcceptance::default()
        };
        let simulated = simulator.step(&mut before, input, world).velocity;
        self.part = output.velocity - simulated;
        simulated
    }

    pub fn add(&mut self, offset: Vec3) {
        self.part += offset;
    }

    pub fn settle(&mut self, velocity: Vec3) {
        self.total = velocity;
    }
}
