use super::sensing::contains_liquid;
use super::terrain;
use super::travel::water_drag;
use crate::collision::{Collision, is_free};
use crate::parameters::MovementParameters;
use crate::state::{MovementState, TravelType};
use crate::world::CollisionWorld;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BounceCorrection {
    pub velocity: f32,
    pub distance: f32,
}

pub(super) struct PostMove<'a> {
    pub parameters: &'a MovementParameters,
    pub world: &'a dyn CollisionWorld,
    pub collision: &'a Collision,
    pub friction: f32,
    pub friction_override: Option<f32>,
    pub bounce: Option<BounceCorrection>,
}

impl PostMove<'_> {
    pub fn run(&self, state: &mut MovementState) {
        let travel = state.travel;
        state.auto_climbing = false;
        if matches!(travel, TravelType::Ground | TravelType::Air | TravelType::Lava) && self.collision.horizontal_collision() && terrain::can_auto_climb(state, self.world) {
            state.velocity.y = self.parameters.climb.auto_climb_speed;
            state.auto_climbing = true;
        }
        self.liquid_drag(state);
        let levitating = travel != TravelType::Flying && self.levitate(state);
        self.gravity(state, levitating);
        self.vertical_drag(state);
        self.friction(state);
        self.climb_out_of_liquid(state);
    }

    fn liquid_drag(&self, state: &mut MovementState) {
        let fluid = &self.parameters.fluid;
        match state.travel {
            TravelType::Water => {
                let drag = water_drag(self.parameters, state);
                state.velocity.x *= drag;
                state.velocity.y *= fluid.water_vertical_drag;
                state.velocity.z *= drag;
            }
            TravelType::Lava => state.velocity *= fluid.lava_drag,
            _ => {}
        }
    }

    fn levitate(&self, state: &mut MovementState) -> bool {
        let Some(amplifier) = state.effects.levitation else {
            return false;
        };
        let ground = &self.parameters.ground;
        state.velocity.y = state.velocity.y * ground.levitation_drag + ground.levitation_rise * (amplifier as f32 + 1.0);
        true
    }

    fn gravity(&self, state: &mut MovementState, levitating: bool) {
        let ground = &self.parameters.ground;
        let fluid = &self.parameters.fluid;
        match state.travel {
            TravelType::Ground | TravelType::Air if !state.auto_climbing && !levitating => {
                let slow_falling = state.velocity.y < 0.0 && state.effects.slow_falling;
                let gravity = if slow_falling { ground.slow_falling_gravity } else { ground.gravity };
                match self.bounce {
                    Some(bounce) => {
                        let speed = bounce.velocity.abs();
                        let time = (speed - (speed * speed + 2.0 * gravity * bounce.distance.abs()).sqrt()).abs() / gravity;
                        state.velocity.y += bounce.velocity.signum() * (1.0 - time) * gravity;
                    }
                    None => state.velocity.y -= gravity,
                }
                if slow_falling {
                    state.fall_distance = 0.0;
                }
            }
            TravelType::Water if !state.swimming && !levitating => state.velocity.y -= fluid.water_gravity,
            TravelType::Lava => state.velocity.y -= fluid.lava_gravity,
            _ => {}
        }
    }

    fn vertical_drag(&self, state: &mut MovementState) {
        match state.travel {
            TravelType::Ground | TravelType::Air if !state.auto_climbing => state.velocity.y *= self.parameters.ground.vertical_drag,
            TravelType::Flying => {
                state.velocity.y *= self.parameters.flight.vertical_drag;
                state.fall_distance = 0.0;
            }
            _ => {}
        }
    }

    fn friction(&self, state: &mut MovementState) {
        if !matches!(state.travel, TravelType::Ground | TravelType::Air | TravelType::Flying) {
            return;
        }
        let ground = &self.parameters.ground;
        let mut factor = self.friction * ground.drag;
        if state.travel == TravelType::Flying
            && let Some(friction_override) = self.friction_override
        {
            factor *= friction_override;
        }
        for axis in [0, 2] {
            let value = &mut state.velocity[axis];
            if value.abs() <= ground.velocity_epsilon {
                *value = 0.0;
            } else {
                *value *= factor;
            }
        }
    }

    fn climb_out_of_liquid(&self, state: &mut MovementState) {
        if !matches!(state.travel, TravelType::Water | TravelType::Lava) || !self.collision.horizontal_collision() {
            return;
        }
        let velocity = state.velocity;
        let offset = Vec3::new(velocity.x, velocity.y + self.parameters.fluid.climb_out_height - self.collision.moved.y, velocity.z);
        let aabb = state.aabb().offset(offset);
        if !contains_liquid(self.world, &aabb) && is_free(self.world, &aabb) {
            state.velocity.y = self.parameters.fluid.climb_out_speed;
        }
    }
}
