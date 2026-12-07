use super::AuthoritativeMovement;
use super::diagnostics::{CorrectionReport, StepAction, StepRecord};
use super::message::{ClientResyncRequest, MovementCorrection};
use super::policy::{CorrectionPolicy, Verdict};
use super::strategy::{MovementOutputs, MovementStrategy, MovementSubjectItem, StepEnvironment, apply_input_flags};
use super::world::LevelCollision;
use crate::entity::components::transform::Transform;
use crate::movement::collision::fits;
use crate::movement::profile::vanilla::{FLY_SPEED, VERTICAL_FLY_SPEED};
use crate::movement::{CollisionWorld, Discrepancy, MovementInput};
use crate::network::handler::play::PlayerInputReceived;
use crate::player::gamemode::{Flight, Gamemode};
use crate::player::movement::locomotion::FEET_ARMOR_SLOT;
use crate::player::wear::{ItemWearRequest, WearTarget};
use bevy_ecs::entity::Entity;
use glam::Vec3;
use tracing::{Level, debug};

const SOUL_SPEED_WEAR_CHANCE: f32 = 0.04;

pub struct PredictedMovement;

impl MovementStrategy for PredictedMovement {
    fn ingest(&self, subject: &mut MovementSubjectItem<'_, '_>, input: MovementInput) {
        if !subject.dead {
            if subject.pending.accepts(input.eye_position) {
                apply_input_flags(&mut subject.flags, &input.flags);
            } else if subject.pending.take_resend() {
                subject.pending.resync(&subject.transform);
            }
        }
        subject.movement.queue.push(input);
        subject.movement.initialized = true;
    }

    fn advance(&self, subject: &mut MovementSubjectItem<'_, '_>, environment: &StepEnvironment<'_>, outputs: &mut MovementOutputs<'_>) {
        let Some((level, blocks)) = environment.world else {
            return;
        };
        let air = Some(blocks.air());
        let config = environment.config;
        let policy = config.correction_policy();
        let entity = subject.entity;
        let movement = &mut *subject.movement;
        let transform = &mut *subject.transform;
        let locomotion = &mut *subject.locomotion;

        if !movement.initialized {
            return;
        }

        if movement.riding {
            if let Some(input) = movement.queue.take_due().pop() {
                movement.rider_input = Some(input);
            }
            movement.state.position = movement.state.feet_from_eye(transform.position);
            movement.state.velocity = Vec3::ZERO;
            return;
        }

        let no_clip = !subject.gamemode.has_collision();
        let flight = Flight::of(subject.gamemode, subject.may_fly);
        movement.state.may_fly = flight.allowed;
        movement.state.no_clip = no_clip;
        movement.state.fly_speed = FLY_SPEED * subject.fly_speed.horizontal;
        movement.state.vertical_fly_speed = VERTICAL_FLY_SPEED * subject.fly_speed.vertical;
        movement.state.creative = *subject.gamemode == Gamemode::Creative;
        subject.effects.apply_to_movement(&mut movement.state.effects);
        if flight.held {
            movement.state.flying = true;
        }

        if subject.pending.take_teleported() {
            movement.state.acceptance.pause();
            movement.state.position = movement.state.feet_from_eye(transform.position);
            movement.state.velocity = Vec3::ZERO;
            movement.state.on_ground = false;
        }
        if let Some(destination) = subject.pending.destination() {
            movement.state.position = movement.state.feet_from_eye(destination);
            movement.state.velocity = Vec3::ZERO;
            movement.state.on_ground = false;
            movement.queue.clear();
            transform.position = destination;
            return;
        }

        let world = LevelCollision {
            level,
            blocks,
            dimension: *subject.dimension,
            air,
            moving: environment.moving,
            collidables: environment.collidables,
        };

        if subject.frozen {
            hold_frozen(entity, movement, transform, CorrectionPolicy { strict: true, ..policy }, outputs);
            return;
        }

        let soul_speed_before = movement.state.soul_speed_boost;
        for input in movement.queue.take_due() {
            let (position_before, velocity_before, on_ground_before) = (movement.state.position, movement.state.velocity, movement.state.on_ground);
            let (eye_before, sprinting_before) = (movement.state.eye_position(), movement.state.sprinting);
            let output = environment.simulator.step(&mut movement.state, &input, &world);
            movement.input_tick = input.tick;

            let reported = movement.state.feet_from_eye(input.eye_position);
            let error = output.position - reported;
            let distance_sq = error.length_squared();
            let verdict = policy.judge(&mut movement.correction, input.tick, output.position, reported);
            let action = match verdict {
                Verdict::Send => StepAction::Corrected,
                Verdict::Nudge(_) => StepAction::Nudged,
                Verdict::Accept(_) => StepAction::AcceptedClient,
                Verdict::Hold => StepAction::KeptServer,
            };

            let (tick_step, client_displacement) = movement.trace.observe(input.tick, reported);
            movement.trace.record(StepRecord {
                tick: input.tick,
                tick_step,
                error,
                client_velocity: input.delta,
                server_velocity: output.velocity,
                client_displacement,
                server_displacement: output.position - position_before,
                medium: output.medium,
                travel: output.phases.travel,
                on_ground: output.on_ground,
                pose: output.pose,
                action,
            });

            let suppressed = action == StepAction::KeptServer && distance_sq > policy.threshold_sq;
            if action == StepAction::Corrected || suppressed {
                if action != StepAction::KeptServer {
                    movement.trace.note_correction();
                }
                if tracing::enabled!(Level::DEBUG) {
                    let detailed = movement.trace.detail_due();
                    let bounds = movement.state.dimensions.bounds();
                    let cell_at = |position: Vec3| world.properties(position.floor().as_ivec3());
                    let report = CorrectionReport {
                        label: match action {
                            StepAction::Corrected => "correction",
                            _ => "correction held by the policy",
                        },
                        tick: input.tick,
                        client_feet: reported,
                        server_feet: output.position,
                        velocity_before,
                        velocity_after: output.velocity,
                        phases: output.phases,
                        on_ground_before,
                        medium: output.medium,
                        state: &movement.state,
                        input: &input,
                        feet_cell: cell_at(output.position),
                        below_cell: cell_at(output.position - Vec3::new(0.0, 0.01, 0.0)),
                        client_position_fits: fits(&world, bounds, reported),
                        server_position_fits: fits(&world, bounds, output.position),
                        threshold: policy.threshold_sq,
                        cooldown: movement.correction.ticks_until_allowed(input.tick, &policy) as u32,
                        trace: &movement.trace,
                    };
                    if detailed || tracing::enabled!(Level::TRACE) {
                        for line in report.lines() {
                            debug!("{line}");
                        }
                    } else {
                        debug!("{}", report.summary());
                    }
                }
            }

            match action {
                StepAction::Corrected => {
                    transform.position = movement.state.eye_position();
                    outputs.corrections.write(MovementCorrection {
                        entity,
                        eye_position: movement.state.eye_position(),
                        velocity: output.velocity,
                        on_ground: output.on_ground,
                        tick: input.tick,
                    });
                }
                StepAction::Nudged | StepAction::AcceptedClient | StepAction::KeptServer => {
                    if let Some(target) = verdict.target() {
                        movement.state.velocity += target - movement.state.position;
                    }
                    transform.position = movement.state.eye_position();
                }
            }
            let jumped = input.flags.jumping && on_ground_before;
            locomotion.travel(eye_before, movement.state.eye_position());
            locomotion.grounded = movement.state.on_ground;
            locomotion.simulated = true;
            if let Some(landing) = output.landing {
                locomotion.land(landing);
            }
            outputs.activity.write_batch(action_message(entity, sprinting_before, movement.state.sprinting, jumped));
            transform.rotation = output.rotation;
            transform.velocity = output.velocity;
            if output.soul_speed_used && rand::random::<f32>() < SOUL_SPEED_WEAR_CHANCE {
                outputs.wear.write(ItemWearRequest {
                    entity,
                    target: WearTarget::Armor(FEET_ARMOR_SLOT),
                    amount: 1,
                });
            }
        }
        if movement.state.soul_speed_boost != soul_speed_before {
            outputs.resyncs.write(ClientResyncRequest {
                entity,
                discrepancy: Discrepancy {
                    attributes: true,
                    ..Discrepancy::default()
                },
            });
        }
    }
}

fn hold_frozen(entity: Entity, movement: &mut AuthoritativeMovement, transform: &mut Transform, policy: CorrectionPolicy, outputs: &mut MovementOutputs<'_>) {
    movement.state.velocity = Vec3::ZERO;
    for input in movement.queue.take_due() {
        movement.input_tick = input.tick;
        transform.rotation = input.rotation;
        let reported = movement.state.feet_from_eye(input.eye_position);
        if policy.judge(&mut movement.correction, input.tick, movement.state.position, reported) == Verdict::Send {
            outputs.corrections.write(MovementCorrection {
                entity,
                eye_position: movement.state.eye_position(),
                velocity: Vec3::ZERO,
                on_ground: movement.state.on_ground,
                tick: input.tick,
            });
        }
    }
    transform.position = movement.state.eye_position();
    transform.velocity = Vec3::ZERO;
}

fn action_message(entity: Entity, sprinting_before: bool, sprinting_after: bool, jumped: bool) -> Option<PlayerInputReceived> {
    let sprinting = (sprinting_before != sprinting_after).then_some(sprinting_after);
    (sprinting.is_some() || jumped).then_some(PlayerInputReceived { entity, sprinting, jumped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprint_changes_and_jumps_are_reported() {
        let message = action_message(Entity::PLACEHOLDER, false, true, true).expect("an action");
        assert_eq!((message.sprinting, message.jumped), (Some(true), true));
        let message = action_message(Entity::PLACEHOLDER, true, false, false).expect("an action");
        assert_eq!((message.sprinting, message.jumped), (Some(false), false));
    }

    #[test]
    fn a_step_without_changes_reports_nothing() {
        assert!(action_message(Entity::PLACEHOLDER, true, true, false).is_none());
    }
}
