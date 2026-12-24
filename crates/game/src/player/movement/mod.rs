pub mod abilities;
#[cfg(test)]
mod benchmark;
pub mod claimed_velocity;
pub mod diagnostics;
pub mod input_queue;
pub mod limits;
pub mod locomotion;
pub mod message;
pub mod net;
pub mod policy;
pub mod predicted;
pub mod reported;
pub mod strategy;
pub mod sync;
pub mod world;

pub use crate::movement::ParametricSimulator;
pub use crate::movement::profile::vanilla::{FLY_SPEED, VERTICAL_FLY_SPEED};
pub use crate::movement::{InputFlags, MovementInput, MovementOutput, MovementSimulator, MovementState};
pub use abilities::{MovementAbilities, MovementAbilitySystems};
pub use message::{ClientReported, ClientResyncRequest, ForcedMoveRequest, MovementCorrection, MovementInputReceived, MovementKickRequest, PlayerTeleported, TeleportAcknowledged};
pub use message::{InputDropReason, InputDropped, KnockbackApplied, MovementStepped};
pub use predicted::PredictedMovement;
pub use reported::ReportedMovement;
pub use strategy::{MovementOutputs, MovementStrategy, MovementSubject, StepEnvironment, is_valid_input, sanitized_input};

use crate::actor::physics::{Collidable, MovingShapes};
use crate::core::config::AppConfigExt;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::{DimensionAccess, Dimensions};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::health::Dead;
use crate::player::server_auth::{MovementMode, ServerAuthConfig};
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport, Player};
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{Finish, FinishStage, PlayerStage, Players, Receive, ReceiveStage};
use crate::server::ServerState;
use crate::world::chunks::net::ClientWorldState;
use bedrock::protocol::v975::packets::MovementPredictionSyncPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use strategy::MovementSubjectItem;
use tracing::{debug, info};

const MAX_QUEUED_INPUTS: usize = 40;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MovementStage {
    Decode,
    Simulate,
    Encode,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Frozen;

#[derive(Component, Clone, Copy, Debug)]
pub struct ClientAcceptanceScale(pub f32);

#[derive(Component)]
pub struct AuthoritativeMovement {
    pub state: MovementState,
    pub queue: input_queue::InputQueue,
    pub reported: Vec<MovementInput>,
    pub initialized: bool,
    pub correction: policy::CorrectionHistory,
    pub client_report: Option<crate::movement::ReportedState>,
    pub trace: diagnostics::StepTrace,
    pub riding: bool,
    pub rider_input: Option<MovementInput>,
    pub input_tick: u64,
    pub motion: UnsentMotion,
    pub claimed_velocity: claimed_velocity::ClaimedVelocity,
}

#[derive(Default, Debug)]
pub struct UnsentMotion {
    entries: Vec<(u64, Vec3)>,
    applied: Vec<(u64, Vec3)>,
}

impl UnsentMotion {
    pub fn record(&mut self, input_tick: u64, velocity: Vec3) {
        self.applied.push((input_tick, velocity));
        match self.entries.last_mut() {
            Some((tick, last)) if *tick == input_tick => *last = velocity,
            _ => self.entries.push((input_tick, velocity)),
        }
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (u64, Vec3)> + '_ {
        self.entries.drain(..)
    }

    pub fn drain_applied(&mut self) -> impl Iterator<Item = (u64, Vec3)> + '_ {
        self.applied.drain(..)
    }
}

impl AuthoritativeMovement {
    pub fn new(feet: Vec3, queue: input_queue::InputQueue) -> Self {
        Self {
            state: MovementState {
                position: feet,
                ..MovementState::default()
            },
            queue,
            reported: Vec::new(),
            initialized: false,
            correction: policy::CorrectionHistory::default(),
            client_report: None,
            trace: diagnostics::StepTrace::default(),
            riding: false,
            rider_input: None,
            input_tick: 0,
            motion: UnsentMotion::default(),
            claimed_velocity: claimed_velocity::ClaimedVelocity::default(),
        }
    }

    pub fn halt_at(&mut self, eye: Vec3) {
        self.queue.clear();
        self.reported.clear();
        self.state.position = self.state.feet_from_eye(eye);
        self.state.velocity = Vec3::ZERO;
        self.state.on_ground = false;
        self.state.acceptance.pause();
    }

    pub fn knockback(&mut self, velocity: Vec3) {
        self.state.velocity = velocity;
        self.state.acceptance.pause();
        self.motion.record(self.input_tick, velocity);
    }
}

#[derive(Resource)]
pub struct MovementSimulatorResource(Box<dyn MovementSimulator>);

impl MovementSimulatorResource {
    pub fn new(simulator: impl MovementSimulator + 'static) -> Self {
        Self(Box::new(simulator))
    }
}

impl std::ops::Deref for MovementSimulatorResource {
    type Target = dyn MovementSimulator;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

pub struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, crate::player::movement::locomotion::Locomotion>();
        app.register_required_components::<Player, crate::player::movement::locomotion::MovementState>();
        app.init_config::<limits::MovementLimitsConfig>();
        app.insert_resource(MovementSimulatorResource::new(ParametricSimulator::vanilla()))
            .add_message::<MovementInputReceived>()
            .add_message::<ClientReported>()
            .add_message::<MovementCorrection>()
            .add_message::<ClientResyncRequest>()
            .add_message::<ForcedMoveRequest>()
            .add_message::<MovementKickRequest>()
            .add_message::<PlayerTeleported>()
            .add_message::<TeleportAcknowledged>()
            .add_message::<InputDropped>()
            .add_message::<MovementStepped>()
            .add_message::<KnockbackApplied>()
            .add_systems(crate::schedule::Actors, publish_knockback.in_set(crate::schedule::SyncStage::Motion))
            .add_systems(Finish, publish_teleports.in_set(FinishStage::Send))
            .add_systems(Players, expire_teleports.in_set(MovementStage::Simulate))
            .configure_sets(Receive, MovementStage::Decode.in_set(ReceiveStage::Decode))
            .configure_sets(Players, (MovementStage::Simulate, MovementStage::Encode).chain().in_set(PlayerStage::Move))
            .configure_sets(Receive, MovementAbilitySystems.in_set(ReceiveStage::Start))
            .configure_sets(Players, MovementAbilitySystems.before(MovementStage::Simulate).in_set(PlayerStage::Move))
            .add_observer(init_authoritative_movement)
            .add_systems(
                Receive,
                (sync::record_client_reports.run_if(movement_enabled), ingest_input)
                    .chain()
                    .after(MovementStage::Decode)
                    .in_set(ReceiveStage::Decode),
            )
            .add_systems(Players, (simulate_movement, sync::detect_resyncs.run_if(movement_enabled)).chain().in_set(MovementStage::Simulate));
        app.route_packet::<PlayerAuthInputPacket<BedrockProtocol>>()
            .route_packet::<MovementPredictionSyncPacket<BedrockProtocol>>()
            .add_systems(
                Receive,
                (
                    net::decode_player_input.in_set(MovementStage::Decode),
                    net::decode_client_report.in_set(MovementStage::Decode).run_if(movement_enabled),
                )
                    .in_set(ReceiveStage::Decode),
            )
            .add_systems(Players, net::apply_equipment.after(MovementAbilitySystems).before(MovementStage::Simulate).in_set(PlayerStage::Move))
            .add_systems(Players, resume_after_loading.before(MovementStage::Simulate).in_set(PlayerStage::Move))
            .add_systems(
                Players,
                ((net::send_corrections, net::send_resyncs).run_if(movement_enabled), net::send_movement_kicks).in_set(MovementStage::Encode),
            )
            .add_systems(crate::schedule::Actors, net::send_forced_moves.in_set(crate::schedule::SyncStage::State));
    }
}

pub fn movement_enabled(config: Res<ServerAuthConfig>) -> bool {
    config.movement.mode != MovementMode::Off
}

fn init_authoritative_movement(trigger: On<Add<Player>>, transforms: Query<&Transform>, config: Res<ServerAuthConfig>, mut commands: Commands) {
    let Ok(transform) = transforms.get(trigger.entity) else {
        return;
    };
    let feet = transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
    commands
        .entity(trigger.entity)
        .insert(AuthoritativeMovement::new(feet, input_queue::InputQueue::new(MAX_QUEUED_INPUTS, config.movement.max_input_burst_ticks)));
}

fn strategy_for(mode: MovementMode) -> &'static dyn MovementStrategy {
    match mode {
        MovementMode::Off => &ReportedMovement,
        MovementMode::Vanilla => &PredictedMovement,
    }
}

fn resume_after_loading(server_state: Res<ServerState>, mut players: Query<(&mut ClientWorldState, &mut AuthoritativeMovement, &Transform)>) {
    for (mut world_state, mut movement, transform) in &mut players {
        if world_state.take_finished(server_state.tick()) {
            movement.halt_at(transform.position);
        }
    }
}

fn publish_knockback(mut players: Query<(Entity, &mut AuthoritativeMovement)>, mut knockbacks: MessageWriter<KnockbackApplied>) {
    for (entity, mut movement) in &mut players {
        knockbacks.write_batch(movement.motion.drain_applied().map(|(tick, velocity)| KnockbackApplied { entity, velocity, tick }));
    }
}

fn publish_teleports(mut players: Query<(Entity, &mut PendingTeleport)>, mut teleported: MessageWriter<PlayerTeleported>) {
    for (entity, mut pending) in &mut players {
        for eye_position in pending.drain_announced() {
            teleported.write(PlayerTeleported { entity, eye_position });
        }
    }
}

type AwaitedTeleport = (Entity, &'static mut PendingTeleport, Option<&'static ClientWorldState>, Option<&'static Session>);

fn expire_teleports(config: Res<ServerAuthConfig>, server_state: Res<ServerState>, mut players: Query<AwaitedTeleport, Without<Dead>>, mut kicks: MessageWriter<MovementKickRequest>) {
    let timeout = config.movement.teleport_timeout_ticks;
    let tick = server_state.tick();
    for (entity, mut pending, world_state, session) in &mut players {
        let loading = world_state.is_some_and(|state| state.is_loading(tick));
        let playing = session.is_none_or(|session| session.get_state() == SessionState::Play);
        if !loading && playing && pending.is_pending() && pending.expires(timeout) {
            info!("kicking {entity} for never acknowledging a teleport");
            kicks.write(MovementKickRequest { entity });
        }
    }
}

fn admit_input(subject: &mut MovementSubjectItem<'_, '_>, tick: i64, handled_teleport: bool, acknowledged: &mut MessageWriter<TeleportAcknowledged>) -> Result<(), InputDropReason> {
    if subject.world_state.is_some_and(|state| state.is_loading(tick)) {
        subject.review.restart();
        return Err(InputDropReason::Loading);
    }
    let was_pending = subject.pending.is_pending();
    if !subject.pending.admits(handled_teleport) {
        subject.review.restart();
        if subject.pending.take_resend() {
            subject.resync_teleport();
        }
        return Err(InputDropReason::TeleportPending);
    }
    if was_pending {
        subject.movement.halt_at(subject.transform.position);
        acknowledged.write(TeleportAcknowledged { entity: subject.entity });
    }
    Ok(())
}

fn ingest_input(
    mut reader: MessageReader<MovementInputReceived>,
    config: Res<ServerAuthConfig>,
    server_state: Res<ServerState>,
    mut subjects: Query<MovementSubject>,
    mut acknowledged: MessageWriter<TeleportAcknowledged>,
    mut dropped: MessageWriter<InputDropped>,
) {
    let strategy = strategy_for(config.movement.mode);
    let tick = server_state.tick();
    for message in reader.read() {
        let Ok(mut subject) = subjects.get_mut(message.entity) else {
            continue;
        };
        if !is_valid_input(&message.input) {
            debug!("ignoring invalid movement from {}: {} {}", subject.identity.name(), message.input.eye_position, message.input.rotation);
            dropped.write(InputDropped {
                entity: message.entity,
                reason: InputDropReason::Invalid,
            });
            continue;
        }
        if let Err(reason) = admit_input(&mut subject, tick, message.input.flags.handled_teleport, &mut acknowledged) {
            dropped.write(InputDropped { entity: message.entity, reason });
            continue;
        }
        strategy.ingest(&mut subject, sanitized_input(message.input));
        subject.report_dropped(&mut dropped);
    }
}

fn simulate_movement(
    simulator: Res<MovementSimulatorResource>,
    config: Res<ServerAuthConfig>,
    limits: Res<limits::MovementLimitsConfig>,
    server_state: Res<ServerState>,
    level: Option<Dimensions>,
    blocks: Option<Res<BlockRegistry>>,
    moving: Option<Res<MovingShapes>>,
    collidables: Query<(&Transform, &Collidable, &DimensionId), Without<AuthoritativeMovement>>,
    mut subjects: Query<MovementSubject>,
    mut outputs: MovementOutputs,
) {
    let collidables: Vec<world::CollidableBox> = collidables
        .iter()
        .map(|(transform, collidable, dimension)| {
            let (min, max) = collidable.bounds(transform.position);
            world::CollidableBox { dimension: *dimension, min, max }
        })
        .collect();
    let strategy = strategy_for(config.movement.mode);
    let environment = StepEnvironment {
        config: &config.movement,
        limits: &limits,
        tick: server_state.tick(),
        simulator: &**simulator,
        world: level.as_ref().map(|level| level as &dyn DimensionAccess).zip(blocks.as_deref()),
        moving: moving.as_deref(),
        collidables: &collidables,
    };
    for mut subject in &mut subjects {
        strategy.advance(&mut subject, &environment, &mut outputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knockback_sets_the_velocity_and_is_stamped_with_the_input_it_lands_after() {
        let mut movement = AuthoritativeMovement::new(Vec3::ZERO, input_queue::InputQueue::new(4, 4));
        movement.input_tick = 119;
        movement.knockback(Vec3::new(0.0, 1.0, 2.0));
        assert_eq!(movement.state.velocity, Vec3::new(0.0, 1.0, 2.0));
        assert_eq!(movement.motion.drain().collect::<Vec<_>>(), vec![(119, Vec3::new(0.0, 1.0, 2.0))]);
    }

    #[test]
    fn halting_keeps_the_correction_history() {
        let mut movement = AuthoritativeMovement::new(Vec3::ZERO, input_queue::InputQueue::new(4, 4));
        movement.correction = policy::CorrectionHistory {
            tick: 50,
            last_correction: Some(48),
            last_external: Some(40),
            divergence: 3,
        };
        let before = movement.correction;
        movement.halt_at(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(movement.correction, before);
    }
}
