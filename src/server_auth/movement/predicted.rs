use super::diagnostics::{CorrectionReport, StepAction, StepRecord};
use super::message::MovementCorrectionMessage;
use super::strategy::{MovementOutputs, MovementStrategy, MovementSubjectItem, StepEnvironment, apply_input_flags};
use super::world::LevelCollision;
use crate::movement::collision::fits;
use crate::movement::profile::vanilla::{FLY_SPEED, VERTICAL_FLY_SPEED};
use crate::movement::{CollisionWorld, MovementInput};
use crate::network::handler::play::PlayerInputMessage;
use crate::player::gamemode::Gamemode;
use bevy_ecs::entity::Entity;
use glam::Vec3;
use tracing::{Level, debug};

const RESYNC_DISTANCE_SQ: f32 = 16.0;

pub struct PredictedMovement;

impl MovementStrategy for PredictedMovement {
    fn ingest(&self, subject: &mut MovementSubjectItem<'_, '_>, input: MovementInput) {
        if !subject.dead && subject.pending.accepts(input.eye_position) {
            apply_input_flags(&mut subject.flags, &input.flags);
        }
        subject.movement.queue.push(input);
        subject.movement.initialized = true;
    }

    fn advance(&self, subject: &mut MovementSubjectItem<'_, '_>, environment: &StepEnvironment<'_>, outputs: &mut MovementOutputs<'_>) {
        let Some((level, blocks)) = environment.world else {
            return;
        };
        let air = blocks.get_block_id("minecraft:air");
        let config = environment.config;
        let threshold = config.correction_threshold;
        let min_delay = config.min_correction_delay_ticks;
        let accept_threshold_sq = config.position_acceptance_threshold.powi(2);
        let resync_distance_sq = RESYNC_DISTANCE_SQ.max(threshold * threshold);
        let entity = subject.entity;
        let movement = &mut *subject.movement;
        let transform = &mut *subject.transform;
        let locomotion = &mut *subject.locomotion;

        if !movement.initialized {
            return;
        }

        let no_clip = !subject.gamemode.has_collision();
        movement.state.may_fly = subject.gamemode.allows_flying();
        movement.state.no_clip = no_clip;
        movement.state.fly_speed = FLY_SPEED * subject.fly_speed.horizontal;
        movement.state.vertical_fly_speed = VERTICAL_FLY_SPEED * subject.fly_speed.vertical;
        movement.state.creative = *subject.gamemode == Gamemode::Creative;
        if no_clip {
            movement.state.flying = true;
        }

        if let Some(destination) = subject.pending.destination() {
            movement.state.position = movement.state.feet_from_eye(destination);
            movement.state.velocity = Vec3::ZERO;
            movement.state.on_ground = false;
            movement.correction_cooldown = 0;
            movement.queue.clear();
            transform.position = destination;
            return;
        }

        let world = LevelCollision {
            level,
            blocks,
            dimension: subject.dimension.0,
            air,
        };

        for input in movement.queue.take_due() {
            let (position_before, velocity_before, on_ground_before) = (movement.state.position, movement.state.velocity, movement.state.on_ground);
            let (eye_before, sprinting_before) = (movement.state.eye_position(), movement.state.sprinting);
            let output = environment.simulator.step(&mut movement.state, &input, &world);

            let reported = movement.state.feet_from_eye(input.eye_position);
            let error = output.position - reported;
            let distance_sq = error.length_squared();
            let mut cooldown = movement.correction_cooldown.saturating_sub(1);
            let should_correct = distance_sq > threshold * threshold && cooldown == 0;

            let action = if distance_sq > resync_distance_sq {
                StepAction::Resynced
            } else if should_correct {
                StepAction::Corrected
            } else if config.accept_client_position && distance_sq < accept_threshold_sq {
                StepAction::AcceptedClient
            } else {
                StepAction::KeptServer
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
                on_ground: output.on_ground,
                pose: output.pose,
                action,
            });

            let suppressed = action == StepAction::KeptServer && distance_sq > threshold * threshold;
            if matches!(action, StepAction::Resynced | StepAction::Corrected) || suppressed {
                if action != StepAction::KeptServer {
                    movement.trace.note_correction();
                }
                if tracing::enabled!(Level::DEBUG) {
                    let detailed = movement.trace.detail_due();
                    let bounds = movement.state.dimensions.bounds();
                    let cell_at = |position: Vec3| world.properties(position.floor().as_ivec3());
                    let report = CorrectionReport {
                        label: match action {
                            StepAction::Resynced => "resync",
                            StepAction::Corrected => "correction",
                            _ => "correction suppressed by cooldown",
                        },
                        tick: input.tick,
                        client_feet: reported,
                        server_feet: output.position,
                        velocity_before,
                        velocity_after: output.velocity,
                        on_ground_before,
                        medium: output.medium,
                        state: &movement.state,
                        input: &input,
                        feet_cell: cell_at(output.position),
                        below_cell: cell_at(output.position - Vec3::new(0.0, 0.01, 0.0)),
                        client_position_fits: fits(&world, bounds, reported),
                        server_position_fits: fits(&world, bounds, output.position),
                        threshold,
                        cooldown,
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
                StepAction::Resynced => {
                    movement.state.position = reported;
                    movement.state.velocity = Vec3::ZERO;
                    movement.state.on_ground = false;
                    transform.position = input.eye_position;
                }
                StepAction::Corrected => {
                    transform.position = movement.state.eye_position();
                    outputs.corrections.write(MovementCorrectionMessage {
                        entity,
                        eye_position: movement.state.eye_position(),
                        velocity: output.velocity,
                        on_ground: output.on_ground,
                        tick: input.tick,
                    });
                    cooldown = min_delay;
                }
                StepAction::AcceptedClient => {
                    transform.position = movement.state.eye_position();
                    movement.state.position = reported;
                    movement.state.velocity = input.delta;
                }
                StepAction::KeptServer => {
                    transform.position = movement.state.eye_position();
                }
            }
            movement.correction_cooldown = cooldown;
            let jumped = input.flags.jumping && on_ground_before;
            locomotion.travel(eye_before, movement.state.eye_position());
            locomotion.grounded = movement.state.on_ground;
            outputs.activity.write_batch(action_message(entity, sprinting_before, movement.state.sprinting, jumped));
            transform.rotation = output.rotation;
            transform.velocity = output.velocity;
        }
    }
}

fn action_message(entity: Entity, sprinting_before: bool, sprinting_after: bool, jumped: bool) -> Option<PlayerInputMessage> {
    let sprinting = (sprinting_before != sprinting_after).then_some(sprinting_after);
    (sprinting.is_some() || jumped).then_some(PlayerInputMessage { entity, sprinting, jumped })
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
