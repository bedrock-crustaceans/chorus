use super::MAX_QUEUED_INPUTS;
use super::message::{InputDropReason, MovementKickRequest};
use super::strategy::{MovementOutputs, MovementStrategy, MovementSubjectItem, StepEnvironment, apply_input_flags};
use crate::movement::{InputFlags, MovementInput};
use crate::network::handler::play::PlayerInputReceived;
use crate::player::fall::is_standing;
use crate::player::gamemode::Flight;
use crate::player::movement::locomotion::{MoveVerdict, glide_allowance};
use glam::Vec3;
use tracing::{debug, info};

const FROZEN_DRIFT: f32 = 0.05;

pub struct ReportedMovement;

impl MovementStrategy for ReportedMovement {
    fn ingest(&self, subject: &mut MovementSubjectItem<'_, '_>, input: MovementInput) {
        if subject.dead {
            return;
        }
        let reported = &mut subject.movement.reported;
        if reported.len() >= MAX_QUEUED_INPUTS {
            reported.remove(0);
            subject.movement.queue.note_dropped(InputDropReason::Overflow);
        }
        let reported = &mut subject.movement.reported;
        reported.push(input);
    }

    fn advance(&self, subject: &mut MovementSubjectItem<'_, '_>, environment: &StepEnvironment<'_>, outputs: &mut MovementOutputs<'_>) {
        let inputs = std::mem::take(&mut subject.movement.reported);
        for input in inputs {
            subject.movement.input_tick = input.tick;
            let position = input.eye_position;
            let limits = environment.limits;
            if subject.pending.is_pending() {
                break;
            }

            if subject.frozen {
                hold_frozen(subject, &input);
                continue;
            }

            if limits.enabled {
                let flight = Flight::of(subject.gamemode, subject.may_fly).allowed || subject.flags.gliding;
                let allowance = glide_allowance(subject.effects.move_allowance(), subject.flags.gliding);
                match subject.review.review(limits, subject.transform.position, position, environment.tick, flight, allowance) {
                    MoveVerdict::Accepted => {}
                    verdict => {
                        debug!("rejecting movement from {}: {} to {}", subject.identity.name(), subject.transform.position, position);
                        subject.resync_teleport();
                        if verdict == MoveVerdict::Kick {
                            info!("{} was kicked for repeated invalid movement", subject.identity.name());
                            outputs.kicks.write(MovementKickRequest { entity: subject.entity });
                        }
                        continue;
                    }
                }
            }

            subject.locomotion.travel(subject.transform.position, position);
            let mut flags = input.flags;
            flags.start_gliding &= !subject.locomotion.grounded;
            apply_input_flags(&mut subject.flags, &flags);
            if let Some(message) = activity(subject.entity, &input.flags) {
                outputs.activity.write(message);
            }

            subject.transform.position = position;
            subject.transform.rotation = input.rotation;
        }

        if let Some((level, blocks)) = environment.world {
            subject.locomotion.grounded = is_standing(level, blocks, *subject.dimension, subject.transform.position - Vec3::Y * subject.movement.state.dimensions.eye_height);
            if subject.locomotion.grounded && subject.flags.gliding {
                subject.flags.gliding = false;
            }
        }
    }
}

fn hold_frozen(subject: &mut MovementSubjectItem<'_, '_>, input: &MovementInput) {
    subject.transform.rotation = input.rotation;
    if input.eye_position.distance_squared(subject.transform.position) > FROZEN_DRIFT * FROZEN_DRIFT {
        subject.resync_teleport();
    }
}

fn activity(entity: bevy_ecs::entity::Entity, flags: &InputFlags) -> Option<PlayerInputReceived> {
    let sprinting = if flags.stop_sprinting {
        Some(false)
    } else if flags.start_sprinting || flags.sprinting {
        Some(true)
    } else {
        None
    };
    let jumped = flags.jumping;
    (sprinting.is_some() || jumped).then_some(PlayerInputReceived { entity, sprinting, jumped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tick;
    use crate::actor::query::Actor;
    use crate::core::config::Config;
    use crate::entity::components::transform::Transform;
    use crate::player::movement::limits::MovementLimitsConfig as LimitConfig;
    use crate::player::movement::locomotion::Locomotion;
    use crate::player::movement::message::MovementInputReceived;
    use crate::player::movement::message::{KnockbackApplied, MovementStepped, PlayerTeleported, TeleportAcknowledged};
    use crate::player::movement::{AuthoritativeMovement, MovementPlugin};
    use crate::player::server_auth::{MovementMode, ServerAuthConfig};
    use crate::player::{PendingTeleport, Player, PlayerFlags, TeleportOptions};
    use crate::server::ServerState;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::*;
    use glam::Vec3;

    fn app(limits: LimitConfig) -> bevy_app::App {
        let mut app = bevy_app::App::new();
        let mut config = ServerAuthConfig::default();
        config.movement.mode = MovementMode::Off;
        app.insert_resource(config)
            .insert_resource(Config::default().with(limits))
            .insert_resource(ServerState::default())
            .init_resource::<crate::registry::item_registry::ItemRegistry>()
            .add_message::<PlayerInputReceived>()
            .add_message::<crate::player::wear::ItemWearRequest>();
        crate::schedule::configure_phases(&mut app);
        app.add_plugins(MovementPlugin);
        app
    }

    fn spawn_player(app: &mut bevy_app::App, position: Vec3) -> Entity {
        let world = app.world_mut();
        world
            .spawn((
                Player,
                Transform { position, ..Transform::default() },
                crate::player::identity::PlayerIdentity::new("Steve".into(), String::new(), None),
                crate::player::effect::Effects::default(),
            ))
            .id()
    }

    fn send(app: &mut bevy_app::App, entity: Entity, position: Vec3) {
        let input = MovementInput {
            eye_position: position,
            ..MovementInput::default()
        };
        app.world_mut().resource_mut::<Messages<MovementInputReceived>>().write(MovementInputReceived { entity, input });
        app.world_mut().run_schedule(Tick);
    }

    #[test]
    fn the_movement_system_applies_the_reported_position_and_counts_distance() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(0.3, 65.62, 0.4));
        let world = app.world_mut();
        assert_eq!(world.get::<Transform>(entity).unwrap().position, Vec3::new(0.3, 65.62, 0.4));
        let mut locomotion = *world.get::<Locomotion>(entity).unwrap();
        assert!((locomotion.take_travelled() - 0.5).abs() < 1e-5);
    }

    #[test]
    fn an_implausible_jump_is_rejected_and_resynced() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(50.0, 65.62, 0.0));
        let world = app.world_mut();
        assert_eq!(world.get::<Transform>(entity).unwrap().position, Vec3::new(0.0, 65.62, 0.0));
        assert!(world.get::<PendingTeleport>(entity).unwrap().is_pending());
        assert_eq!(world.get_mut::<PendingTeleport>(entity).unwrap().drain_outgoing().count(), 1);
    }

    #[test]
    fn repeated_violations_kick() {
        let limits = LimitConfig {
            max_violations: 2,
            ..LimitConfig::default()
        };
        let mut app = app(limits);
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(50.0, 65.62, 0.0));
        let kicks = |app: &mut bevy_app::App| app.world().resource::<Messages<MovementKickRequest>>().len();
        assert_eq!(kicks(&mut app), 0);
        send_handled(&mut app, entity, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(60.0, 65.62, 0.0));
        assert_eq!(kicks(&mut app), 1);
    }

    fn kicked_after(app: &mut bevy_app::App, ticks: u32) -> usize {
        let mut kicks = 0;
        for _ in 0..ticks {
            app.world_mut().run_schedule(Tick);
            kicks += app.world_mut().resource_mut::<Messages<MovementKickRequest>>().drain().count();
        }
        kicks
    }

    #[test]
    fn a_teleport_that_is_never_acknowledged_kicks_once_after_the_timeout() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.teleport_timeout_ticks = 5;
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        teleport_away(&mut app, entity);
        assert_eq!(kicked_after(&mut app, 4), 0);
        assert_eq!(kicked_after(&mut app, 1), 1);
        assert_eq!(kicked_after(&mut app, 20), 0);
    }

    #[test]
    fn an_acknowledged_teleport_never_kicks_and_is_announced_both_ways() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.teleport_timeout_ticks = 5;
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        teleport_away(&mut app, entity);
        app.world_mut().run_schedule(crate::schedule::Finish);
        let teleported: Vec<_> = app.world_mut().resource_mut::<Messages<PlayerTeleported>>().drain().collect();
        assert_eq!(teleported.len(), 1);
        assert!(teleported[0].eye_position.distance(Vec3::new(100.0, 65.62, 0.0)) < 1e-4, "{}", teleported[0].eye_position);
        send_handled(&mut app, entity, Vec3::new(100.0, 65.62, 0.0));
        assert_eq!(app.world_mut().resource_mut::<Messages<TeleportAcknowledged>>().drain().count(), 1);
        assert_eq!(kicked_after(&mut app, 20), 0);
    }

    #[test]
    fn loading_time_does_not_count_towards_the_teleport_timeout() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.teleport_timeout_ticks = 5;
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        app.world_mut().entity_mut(entity).insert(crate::world::chunks::net::ClientWorldState::loading_since(0));
        teleport_away(&mut app, entity);
        assert_eq!(kicked_after(&mut app, 20), 0);
    }

    fn vanilla_app_with_floor() -> bevy_app::App {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.mode = MovementMode::Vanilla;
        let mut blocks = crate::registry::block_registry::BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        app.world_mut().init_resource::<crate::level::DimensionIndex>();
        crate::block_edit::tests::spawn_level(app.world_mut(), crate::block_edit::tests::flat_dimension(&blocks));
        app.insert_resource(blocks);
        app
    }

    fn feet_height(app: &bevy_app::App, entity: Entity) -> f32 {
        app.world().get::<AuthoritativeMovement>(entity).unwrap().state.position.y
    }

    fn run(app: &mut bevy_app::App, ticks: u32) {
        for _ in 0..ticks {
            app.world_mut().run_schedule(Tick);
        }
    }

    #[test]
    fn a_silent_player_falls_and_takes_knockback_after_the_grace() {
        let mut app = vanilla_app_with_floor();
        let grace = ServerAuthConfig::default().movement.silent_input_grace_ticks;
        let floor = 4.0;
        let start = Vec3::new(8.0, floor + 10.0 + 1.62, 8.0);
        let entity = spawn_player(&mut app, start);
        send_input(
            &mut app,
            entity,
            MovementInput {
                eye_position: start,
                tick: 1,
                ..MovementInput::default()
            },
        );
        let after_input = feet_height(&app, entity);
        run(&mut app, grace);
        assert_eq!(feet_height(&app, entity), after_input);
        run(&mut app, 60);
        assert!((feet_height(&app, entity) - floor).abs() < 1e-3, "{} {floor}", feet_height(&app, entity));
        assert!(app.world().get::<Transform>(entity).unwrap().position.distance(Vec3::new(8.0, floor + 1.62, 8.0)) < 1e-2);
        app.world_mut().get_mut::<AuthoritativeMovement>(entity).unwrap().knockback(Vec3::new(0.0, 0.5, 0.0));
        run(&mut app, 1);
        assert!(feet_height(&app, entity) > floor + 0.4, "{}", feet_height(&app, entity));
    }

    #[test]
    fn a_silent_player_hovers_when_the_grace_is_disabled() {
        let mut app = vanilla_app_with_floor();
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.silent_input_grace_ticks = 0;
        let entity = spawn_player(&mut app, Vec3::new(8.0, 100.0, 8.0));
        send_input(
            &mut app,
            entity,
            MovementInput {
                eye_position: Vec3::new(8.0, 100.0, 8.0),
                tick: 1,
                ..MovementInput::default()
            },
        );
        let height = feet_height(&app, entity);
        run(&mut app, 200);
        assert_eq!(feet_height(&app, entity), height);
    }

    #[test]
    fn each_simulated_step_and_knockback_is_published() {
        let mut app = vanilla_app_with_floor();
        let start = Vec3::new(8.0, 4.0 + 1.62, 8.0);
        let entity = spawn_player(&mut app, start);
        send_input(
            &mut app,
            entity,
            MovementInput {
                eye_position: start,
                tick: 7,
                ..MovementInput::default()
            },
        );
        let steps: Vec<_> = app.world_mut().resource_mut::<Messages<MovementStepped>>().drain().collect();
        assert_eq!(steps.len(), 1);
        assert_eq!((steps[0].entity, steps[0].tick, steps[0].corrected), (entity, 7, false));
        assert!(steps[0].claimed_feet.is_some_and(|feet| feet.distance(Vec3::new(8.0, 4.0, 8.0)) < 1e-4));
        app.world_mut().get_mut::<AuthoritativeMovement>(entity).unwrap().knockback(Vec3::new(0.0, 0.4, 0.0));
        run(&mut app, 1);
        let knockbacks: Vec<_> = app.world_mut().resource_mut::<Messages<KnockbackApplied>>().drain().collect();
        assert_eq!(knockbacks.len(), 1);
        assert_eq!((knockbacks[0].velocity, knockbacks[0].tick), (Vec3::new(0.0, 0.4, 0.0), 7));
    }

    #[test]
    fn the_acceptance_scale_bounds_how_far_a_claim_moves_the_server() {
        let offset = |scale: Option<f32>| {
            let mut app = vanilla_app_with_floor();
            let start = Vec3::new(8.0, 4.0 + 1.62, 8.0);
            let entity = spawn_player(&mut app, start);
            if let Some(scale) = scale {
                app.world_mut().entity_mut(entity).insert(crate::player::movement::ClientAcceptanceScale(scale));
            }
            let mut widest: f32 = 0.0;
            for tick in 1..=30 {
                let feet = app.world().get::<AuthoritativeMovement>(entity).unwrap().state.position;
                let claim = feet + Vec3::new(0.09, 1.62, 0.0);
                send_input(
                    &mut app,
                    entity,
                    MovementInput {
                        eye_position: claim,
                        tick,
                        ..MovementInput::default()
                    },
                );
                for step in app.world_mut().resource_mut::<Messages<MovementStepped>>().drain() {
                    widest = widest.max(step.accepted_offset.x);
                }
            }
            widest
        };
        assert!(offset(None) > 0.05, "{}", offset(None));
        assert_eq!(offset(Some(0.0)), 0.0);
    }

    #[test]
    fn hostile_client_ticks_are_simulated_and_corrected() {
        let mut app = vanilla_app_with_floor();
        let start = Vec3::new(8.0, 4.0 + 1.62, 8.0);
        let entity = spawn_player(&mut app, start);
        let ticks = [1 << 63, 0, u64::MAX, 1, u64::MAX - 1, 200, (1 << 63) + 200];
        for tick in ticks {
            send_input(
                &mut app,
                entity,
                MovementInput {
                    eye_position: start + Vec3::new(5.0, 0.0, 0.0),
                    tick,
                    ..MovementInput::default()
                },
            );
        }
        let stepped: Vec<u64> = app.world_mut().resource_mut::<Messages<MovementStepped>>().drain().map(|step| step.tick).collect();
        assert_eq!(stepped, ticks);
        assert!(app.world().get::<Transform>(entity).unwrap().position.distance(start) < 1e-3);
    }

    const FLOOR: f32 = 4.0;

    fn steps_claiming(height: f32, offset: Vec3, knockback: Option<Vec3>) -> Vec<MovementStepped> {
        let mut app = vanilla_app_with_floor();
        let entity = spawn_player(&mut app, Vec3::new(8.0, FLOOR + height + 1.62, 8.0));
        for tick in 1..=30 {
            let mut movement = app.world_mut().get_mut::<AuthoritativeMovement>(entity).unwrap();
            if let Some(velocity) = knockback.filter(|_| tick == 20) {
                movement.knockback(velocity);
            }
            let expected = movement.state.position + movement.state.velocity;
            let input = MovementInput {
                eye_position: expected.with_y(expected.y.max(FLOOR)) + offset + Vec3::Y * 1.62,
                tick,
                ..MovementInput::default()
            };
            send_input(&mut app, entity, input);
        }
        let mut messages = app.world_mut().resource_mut::<Messages<MovementStepped>>();
        messages.drain().collect()
    }

    fn widest(steps: &[MovementStepped], of: impl Fn(&MovementStepped) -> Vec3) -> f32 {
        steps.iter().map(|step| of(step).length()).fold(0.0, f32::max)
    }

    #[test]
    fn claims_never_enter_the_published_velocity() {
        for (height, offset, influence) in [
            (0.0, Vec3::new(0.0045, 0.0, 0.0), 0.005),
            (0.0, Vec3::new(0.3, 0.0, 0.0), 0.005),
            (60.0, Vec3::new(0.0045, 0.0, 0.0), 0.03),
            (60.0, Vec3::new(0.0, 0.0045, 0.0), 0.06),
            (60.0, Vec3::new(0.09, 0.0, 0.0), 0.0),
        ] {
            let honest = steps_claiming(height, Vec3::ZERO, None);
            let claimed = steps_claiming(height, offset, None);
            assert_eq!(honest.len(), claimed.len());
            for (honest, claimed) in honest.iter().zip(&claimed) {
                assert!((honest.velocity - claimed.velocity).length() < 2e-4, "{offset}: {} {}", honest.velocity, claimed.velocity);
            }
            assert!(widest(&honest, |step| step.client_velocity) < 1e-3);
            assert!(widest(&claimed, |step| step.client_velocity) >= influence);
        }
    }

    #[test]
    fn a_velocity_the_server_sets_is_not_the_clients() {
        let offset = Vec3::new(0.0045, 0.0, 0.0);
        let steps = steps_claiming(60.0, offset, Some(Vec3::new(0.0, 0.4, 0.0)));
        assert!(steps[18].client_velocity.x > 0.02, "{}", steps[18].client_velocity);
        assert_eq!(steps[19].client_velocity, Vec3::ZERO);
    }

    fn send_handled(app: &mut bevy_app::App, entity: Entity, position: Vec3) {
        let input = MovementInput {
            eye_position: position,
            flags: InputFlags {
                handled_teleport: true,
                ..InputFlags::default()
            },
            ..MovementInput::default()
        };
        app.world_mut().resource_mut::<Messages<MovementInputReceived>>().write(MovementInputReceived { entity, input });
        app.world_mut().run_schedule(Tick);
    }

    fn teleport_away(app: &mut bevy_app::App, entity: Entity) {
        let world = app.world_mut();
        let mut query = world.query::<Actor>();
        query.get_mut(world, entity).unwrap().teleport(Vec3::new(100.0, 64.0, 0.0), TeleportOptions::default());
    }

    #[test]
    fn inputs_are_dropped_until_the_client_reports_the_teleport_handled() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        teleport_away(&mut app, entity);
        send(&mut app, entity, Vec3::new(0.2, 65.62, 0.0));
        assert!(app.world().get::<Transform>(entity).unwrap().position.distance(Vec3::new(100.0, 65.62, 0.0)) < 1e-4);
        send(&mut app, entity, Vec3::new(100.1, 65.62, 0.0));
        assert!(app.world().get::<PendingTeleport>(entity).unwrap().is_pending());
        assert!(app.world().get::<Transform>(entity).unwrap().position.distance(Vec3::new(100.0, 65.62, 0.0)) < 1e-4);
        send_handled(&mut app, entity, Vec3::new(100.1, 65.62, 0.0));
        assert!(!app.world().get::<PendingTeleport>(entity).unwrap().is_pending());
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(100.1, 65.62, 0.0));
    }

    #[test]
    fn flags_of_inputs_dropped_for_a_teleport_are_not_applied() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        teleport_away(&mut app, entity);
        let sneaking = MovementInput {
            flags: InputFlags {
                sneaking: true,
                ..InputFlags::default()
            },
            ..MovementInput::default()
        };
        send_input(&mut app, entity, sneaking);
        assert!(!app.world().get::<PlayerFlags>(entity).unwrap().sneaking);
    }

    #[test]
    fn vanilla_mode_queues_nothing_until_the_teleport_is_handled_and_then_starts_from_that_input() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.mode = MovementMode::Vanilla;
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        teleport_away(&mut app, entity);
        send(&mut app, entity, Vec3::new(0.1, 65.62, 0.0));
        assert_eq!(app.world().get::<AuthoritativeMovement>(entity).unwrap().queue.len(), 0);
        send_handled(&mut app, entity, Vec3::new(100.0, 65.62, 0.0));
        let movement = app.world().get::<AuthoritativeMovement>(entity).unwrap();
        assert_eq!(movement.queue.len(), 1);
        assert!(movement.state.feet_from_eye(Vec3::new(100.0, 65.62, 0.0)).distance(movement.state.position) < 1e-4);
    }

    #[test]
    fn inputs_are_dropped_while_the_client_is_loading() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        app.world_mut().entity_mut(entity).insert(crate::world::chunks::net::ClientWorldState::loading_since(0));
        send(&mut app, entity, Vec3::new(0.3, 65.62, 0.0));
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(0.0, 65.62, 0.0));
        app.world_mut().get_mut::<crate::world::chunks::net::ClientWorldState>(entity).unwrap().take_finished(1000);
        send(&mut app, entity, Vec3::new(0.3, 65.62, 0.0));
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(0.3, 65.62, 0.0));
    }

    #[test]
    fn disabled_limits_still_wait_for_the_teleport() {
        let limits = LimitConfig {
            enabled: false,
            ..LimitConfig::default()
        };
        let mut app = app(limits);
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(500.0, 65.62, 0.0));
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(500.0, 65.62, 0.0));
    }

    #[test]
    fn flags_follow_the_reported_input() {
        let mut app = app(LimitConfig::default());
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        let input = MovementInput {
            eye_position: Vec3::new(0.1, 65.62, 0.0),
            flags: InputFlags {
                sneaking: true,
                ..InputFlags::default()
            },
            ..MovementInput::default()
        };
        app.world_mut().resource_mut::<Messages<MovementInputReceived>>().write(MovementInputReceived { entity, input });
        app.world_mut().run_schedule(Tick);
        assert!(app.world().get::<PlayerFlags>(entity).unwrap().sneaking);
    }

    #[test]
    fn sprint_and_jump_flags_produce_activity() {
        let sprint = activity(
            Entity::PLACEHOLDER,
            &InputFlags {
                start_sprinting: true,
                ..InputFlags::default()
            },
        )
        .unwrap();
        assert_eq!((sprint.sprinting, sprint.jumped), (Some(true), false));
        let stop = activity(
            Entity::PLACEHOLDER,
            &InputFlags {
                stop_sprinting: true,
                sprinting: true,
                ..InputFlags::default()
            },
        )
        .unwrap();
        assert_eq!(stop.sprinting, Some(false));
        let jump = activity(
            Entity::PLACEHOLDER,
            &InputFlags {
                jumping: true,
                ..InputFlags::default()
            },
        )
        .unwrap();
        assert_eq!((jump.sprinting, jump.jumped), (None, true));
        assert!(activity(Entity::PLACEHOLDER, &InputFlags::default()).is_none());
    }

    #[test]
    fn vanilla_mode_leaves_the_transform_to_the_simulator() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.mode = MovementMode::Vanilla;
        let entity = spawn_player(&mut app, Vec3::new(0.0, 65.62, 0.0));
        send(&mut app, entity, Vec3::new(0.3, 65.62, 0.4));
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(0.0, 65.62, 0.0));
        assert!(app.world().get::<AuthoritativeMovement>(entity).unwrap().initialized);
    }

    fn send_input(app: &mut bevy_app::App, entity: Entity, input: MovementInput) {
        app.world_mut().resource_mut::<Messages<MovementInputReceived>>().write(MovementInputReceived { entity, input });
        app.world_mut().run_schedule(Tick);
    }

    #[test]
    fn a_frozen_player_is_resynced_to_where_it_froze_but_may_look_around() {
        let mut app = app(LimitConfig::default());
        let start = Vec3::new(0.0, 65.62, 0.0);
        let entity = spawn_player(&mut app, start);
        app.world_mut().entity_mut(entity).insert(crate::player::movement::Frozen);
        let rotation = glam::Vec2::new(10.0, 90.0);
        send_input(
            &mut app,
            entity,
            MovementInput {
                eye_position: Vec3::new(0.3, 65.62, 0.0),
                rotation,
                ..MovementInput::default()
            },
        );
        let transform = *app.world().get::<Transform>(entity).unwrap();
        assert_eq!((transform.position, transform.rotation), (start, rotation));
        let outgoing: Vec<_> = app.world_mut().get_mut::<PendingTeleport>(entity).unwrap().drain_outgoing().collect();
        assert_eq!(outgoing.len(), 1);
        assert_eq!((outgoing[0].eye, outgoing[0].rotation), (start, rotation));
    }

    #[test]
    fn a_frozen_player_standing_still_is_left_alone_and_thawing_lets_it_move() {
        let mut app = app(LimitConfig::default());
        let start = Vec3::new(0.0, 65.62, 0.0);
        let entity = spawn_player(&mut app, start);
        app.world_mut().entity_mut(entity).insert(crate::player::movement::Frozen);
        send(&mut app, entity, start);
        assert!(!app.world().get::<PendingTeleport>(entity).unwrap().is_pending());
        app.world_mut().entity_mut(entity).remove::<crate::player::movement::Frozen>();
        send(&mut app, entity, Vec3::new(0.3, 65.62, 0.0));
        assert_eq!(app.world().get::<Transform>(entity).unwrap().position, Vec3::new(0.3, 65.62, 0.0));
    }

    #[test]
    fn a_frozen_player_is_corrected_back_under_vanilla_movement() {
        let mut app = app(LimitConfig::default());
        app.world_mut().resource_mut::<ServerAuthConfig>().movement.mode = MovementMode::Vanilla;
        let mut blocks = crate::registry::block_registry::BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        app.insert_resource(blocks);
        let level = app.world_mut().spawn(crate::level::Level::in_memory("test", 0)).id();
        app.insert_resource(crate::level::DefaultLevel(level));
        let start = Vec3::new(0.5, 65.62, 0.5);
        let entity = spawn_player(&mut app, start);
        app.world_mut().entity_mut(entity).insert(crate::player::movement::Frozen);
        let rotation = glam::Vec2::new(0.0, 45.0);
        send_input(
            &mut app,
            entity,
            MovementInput {
                eye_position: Vec3::new(3.5, 65.62, 0.5),
                rotation,
                tick: 1,
                ..MovementInput::default()
            },
        );
        let corrections: Vec<_> = app.world_mut().resource_mut::<Messages<crate::player::movement::MovementCorrection>>().drain().collect();
        assert_eq!(corrections.len(), 1);
        assert!(corrections[0].eye_position.distance(start) < 1e-4);
        assert_eq!(corrections[0].velocity, Vec3::ZERO);
        let transform = *app.world().get::<Transform>(entity).unwrap();
        assert!(transform.position.distance(start) < 1e-4);
        assert_eq!(transform.rotation, rotation);
    }
}
