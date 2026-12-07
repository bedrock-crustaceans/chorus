pub mod abilities;
#[cfg(test)]
mod benchmark;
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
pub use message::{ClientReported, ClientResyncRequest, ForcedMoveRequest, MovementCorrection, MovementInputReceived, MovementKickRequest};
pub use predicted::PredictedMovement;
pub use reported::ReportedMovement;
pub use strategy::{MovementOutputs, MovementStrategy, MovementSubject, StepEnvironment, is_valid_input, sanitized_input};

use crate::actor::physics::{Collidable, MovingShapes};
use crate::core::config::AppConfigExt;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::Level;
use crate::player::server_auth::{MovementMode, ServerAuthConfig};
use crate::player::{PLAYER_EYE_HEIGHT, Player};
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players, Receive, ReceiveStage};
use crate::server::ServerState;
use bedrock::protocol::v975::packets::MovementPredictionSyncPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use tracing::debug;

const MAX_QUEUED_INPUTS: usize = 40;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MovementStage {
    Decode,
    Simulate,
    Encode,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Frozen;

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
}

#[derive(Default, Debug)]
pub struct UnsentMotion {
    entries: Vec<(u64, Vec3)>,
}

impl UnsentMotion {
    pub fn record(&mut self, input_tick: u64, velocity: Vec3) {
        match self.entries.last_mut() {
            Some((tick, last)) if *tick == input_tick => *last = velocity,
            _ => self.entries.push((input_tick, velocity)),
        }
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (u64, Vec3)> + '_ {
        self.entries.drain(..)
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
        }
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

fn ingest_input(mut reader: MessageReader<MovementInputReceived>, config: Res<ServerAuthConfig>, mut subjects: Query<MovementSubject>) {
    let strategy = strategy_for(config.movement.mode);
    for message in reader.read() {
        let Ok(mut subject) = subjects.get_mut(message.entity) else {
            continue;
        };
        if !is_valid_input(&message.input) {
            debug!("ignoring invalid movement from {}: {} {}", subject.identity.name(), message.input.eye_position, message.input.rotation);
            continue;
        }
        strategy.ingest(&mut subject, sanitized_input(message.input));
    }
}

fn simulate_movement(
    simulator: Res<MovementSimulatorResource>,
    config: Res<ServerAuthConfig>,
    limits: Res<limits::MovementLimitsConfig>,
    server_state: Res<ServerState>,
    level: Option<Res<Level>>,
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
        world: level.as_deref().zip(blocks.as_deref()),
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
}
