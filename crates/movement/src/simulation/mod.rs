mod input;
mod inside;
mod post;
mod posture;
mod sensing;
mod terrain;
mod travel;

#[cfg(test)]
mod tests;

use crate::acceptance::ClientMove;
use crate::collision::{self, Collision, MoveRequest};
use crate::depenetration::move_towards_closest_space;
use crate::parameters::MovementParameters;
use crate::simulator::MovementSimulator;
use crate::state::{InputFlags, Landing, MovementAttributes, MovementInput, MovementOutput, MovementState, StepPhases};
use crate::world::{BodyMotion, CollisionWorld};
use glam::{IVec3, Vec3};
use post::{BounceCorrection, PostMove};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MobControl {
    pub local: Vec3,
    pub jumping: bool,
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

    pub fn step_mob(&self, state: &mut MovementState, control: &mut MobControl, world: &dyn CollisionWorld) -> MovementOutput {
        let parameters = &self.parameters;
        let sensing = sensing::sense(parameters, state, world);
        control.local *= parameters.input.impulse_scale;
        let flags = InputFlags {
            jump_held: control.jumping,
            ..InputFlags::default()
        };
        let start = state.velocity;
        input::jump(parameters, state, &flags, sensing, world);
        self.travel(state, &flags, control.local, sensing, None, world, start)
    }

    #[allow(clippy::too_many_arguments)]
    fn travel(&self, state: &mut MovementState, flags: &InputFlags, local: Vec3, sensing: sensing::Sensing, friction_override: Option<f32>, world: &dyn CollisionWorld, start: Vec3) -> MovementOutput {
        let parameters = &self.parameters;
        let after_input = state.velocity;
        state.travel = travel::travel_type(state, sensing);
        let descending = terrain::descends_through_blocks(state, flags, world);
        let friction = travel::pre_move(parameters, state, flags, local, world);
        let after_pre_move = state.velocity;
        let height_before = state.position.y;
        let position_before = state.position;
        let (collision, bounce) = self.move_entity(state, flags.sneaking && !state.flying, descending, world);
        let after_collision = state.velocity;
        let towards_closest_space = state.depenetration.after_move(&parameters.collision, collision.penetration, parameters.body.push_towards_closest_space);
        let landing = check_fall(state, state.position.y - height_before, collision.standing_on);
        PostMove {
            parameters,
            world,
            collision: &collision,
            friction,
            friction_override,
            bounce,
        }
        .run(state);
        inside::stand_on(parameters, state, world, collision.standing_on);
        inside::entity_inside(parameters, state, world);
        if towards_closest_space && !state.no_clip {
            let aabb = state.dimensions.bounds().at_feet(state.position);
            state.velocity = move_towards_closest_space(&parameters.collision, world, &aabb, state.velocity);
        }
        let soul_speed_used = terrain::update_soul_speed(parameters, state, world, state.position - position_before);

        MovementOutput {
            phases: StepPhases {
                travel: state.travel,
                start,
                after_input,
                after_pre_move,
                requested: collision.requested,
                moved: collision.position - position_before,
                after_collision,
                after_post_move: state.velocity,
            },
            position: state.position,
            velocity: state.velocity,
            rotation: state.rotation,
            on_ground: state.on_ground,
            teleported: false,
            pose: state.pose,
            medium: state.medium(),
            landing,
            soul_speed_used,
            accepted_offset: collision.accepted_offset,
        }
    }

    fn move_entity(&self, state: &mut MovementState, sneak_edge: bool, descending: bool, world: &dyn CollisionWorld) -> (Collision, Option<BounceCorrection>) {
        let parameters = &self.parameters;
        let report = state.client_move.take();
        let mut delta = state.velocity;
        if state.slowdown != Vec3::ZERO {
            delta *= state.slowdown;
            state.velocity = Vec3::ZERO;
            state.slowdown = Vec3::ZERO;
            state.fall_distance = 0.0;
        }
        if state.no_clip {
            let collision = Collision::unobstructed(state.position, delta);
            state.position = collision.position;
            state.on_ground = false;
            state.horizontal_collision = false;
            state.vertical_collision = false;
            return (collision, None);
        }

        let collision = collision::collide(
            world,
            &parameters.collision,
            MoveRequest {
                position: state.position,
                bounds: state.dimensions.bounds(),
                delta,
                on_ground: state.on_ground,
                flying: state.flying,
                sneak_edge,
                motion: BodyMotion {
                    fall_distance: state.fall_distance,
                    sneaking: state.sneaking,
                    descending,
                },
                step_height: parameters.body.step_height,
                depenetration: state.depenetration.limit(&parameters.collision, parameters.body.depenetration_floor),
                acceptance: state.acceptance.request(parameters.acceptance, report),
            },
        );
        if let Some(budget) = collision.acceptance_budget {
            state.acceptance.budget = budget;
        }
        if collision.sneak_stopped_x {
            state.velocity.x = 0.0;
        }
        if collision.sneak_stopped_z {
            state.velocity.z = 0.0;
        }
        state.position = collision.position;

        let restitution = self.restitution(state, &collision, world);
        let falling_speed = state.velocity.y;
        if !collision.unloaded {
            if collision.collided_x {
                state.velocity.x = 0.0;
            }
            if collision.collided_z {
                state.velocity.z = 0.0;
            }
        }
        if collision.vertical_collision {
            state.velocity.y = 0.0;
        }
        let bounce = restitution.map(|restitution| {
            state.velocity.y += restitution;
            BounceCorrection {
                velocity: falling_speed,
                distance: collision.requested.y,
            }
        });

        state.on_ground = collision.on_ground;
        state.horizontal_collision = collision.horizontal_collision();
        state.vertical_collision = collision.vertical_collision;
        (collision, bounce.filter(|bounce| bounce.distance != 0.0))
    }

    fn restitution(&self, state: &MovementState, collision: &Collision, world: &dyn CollisionWorld) -> Option<f32> {
        let falling_speed = state.velocity.y;
        if !collision.vertical_collision || state.sneaking || falling_speed >= 0.0 || falling_speed.abs() < self.parameters.blocks.bounce_threshold {
            return None;
        }
        let bounciness = world.properties(collision.standing_on?).bounciness;
        if bounciness.abs() <= f32::EPSILON || (bounciness + 1.0).abs() <= f32::EPSILON {
            return None;
        }
        let restitution = -falling_speed * bounciness;
        (restitution > 0.0).then_some(restitution)
    }
}

fn check_fall(state: &mut MovementState, moved_y: f32, standing_on: Option<IVec3>) -> Option<Landing> {
    if state.was_in_water {
        state.fall_distance = 0.0;
    }
    if !state.on_ground {
        state.fall_distance = if moved_y < 0.0 { state.fall_distance - moved_y } else { 0.0 };
        return None;
    }
    if state.fall_distance <= 0.0 {
        return None;
    }
    let distance = std::mem::take(&mut state.fall_distance);
    Some(Landing { distance, block: standing_on })
}

impl MovementSimulator for ParametricSimulator {
    fn reported_attributes(&self, state: &MovementState) -> MovementAttributes {
        MovementAttributes {
            speed: travel::attribute_speed(&self.parameters, state),
            ..state.attributes
        }
    }

    fn step(&self, state: &mut MovementState, input: &MovementInput, world: &dyn CollisionWorld) -> MovementOutput {
        let parameters = &self.parameters;
        let flags = &input.flags;
        let start = state.velocity;
        let sensing = sensing::sense(parameters, state, world);
        state.client_move = Some(ClientMove {
            position: state.feet_from_eye(input.eye_position),
            horizontal_collision: flags.horizontal_collision,
            vertical_collision: flags.vertical_collision,
        });

        let vector = input::move_vector(parameters, state, input);
        state.apply_flags(flags);
        state.rotation = input.rotation;
        posture::update(parameters, state);
        let friction_override = input::vertical_fly_control(parameters, state, flags, vector);
        input::water_sink(parameters, state, flags);
        input::glide_input(parameters, state, flags);
        let local = Vec3::new(vector.x, 0.0, vector.y) * parameters.input.impulse_scale;
        input::jump(parameters, state, flags, sensing, world);
        input::swim_control(parameters, state, flags);

        self.travel(state, flags, local, sensing, friction_override, world, start)
    }
}
