use super::message::{ClientResyncRequest, InputDropped, MovementCorrection, MovementKickRequest, MovementStepped};
use super::{AuthoritativeMovement, ClientAcceptanceScale, Frozen};
use crate::actor::physics::MovingShapes;
use crate::entity::components::transform::Transform;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::movement::{InputFlags, MovementInput, MovementSimulator};
use crate::network::handler::play::PlayerInputReceived;
use crate::player::effect::Effects;
use crate::player::gamemode::{FlySpeed, Gamemode, MayFly};
use crate::player::health::Dead;
use crate::player::identity::PlayerIdentity;
use crate::player::movement::limits::MovementLimitsConfig as LimitConfig;
use crate::player::movement::locomotion::{Locomotion, MovementState as ReviewState};
use crate::player::server_auth::MovementConfig;
use crate::player::wear::ItemWearRequest;
use crate::player::{PendingTeleport, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::world::chunks::net::ClientWorldState;
use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use glam::{Vec2, Vec3};

const MAX_HORIZONTAL_POSITION: f32 = 3.0e7;
const MAX_VERTICAL_POSITION: f32 = 2048.0;

#[derive(QueryData)]
#[query_data(mutable)]
pub struct MovementSubject {
    pub entity: Entity,
    pub movement: &'static mut AuthoritativeMovement,
    pub transform: &'static mut Transform,
    pub dimension: &'static DimensionId,
    pub gamemode: &'static Gamemode,
    pub fly_speed: &'static FlySpeed,
    pub may_fly: Option<&'static MayFly>,
    pub pending: &'static mut PendingTeleport,
    pub locomotion: &'static mut Locomotion,
    pub review: &'static mut ReviewState,
    pub flags: &'static mut PlayerFlags,
    pub effects: &'static Effects,
    pub identity: &'static PlayerIdentity,
    pub dead: Has<Dead>,
    pub frozen: Has<Frozen>,
    pub acceptance_scale: Option<&'static ClientAcceptanceScale>,
    pub world_state: Option<&'static ClientWorldState>,
}

impl MovementSubjectItem<'_, '_> {
    pub fn report_dropped(&mut self, dropped: &mut MessageWriter<InputDropped>) {
        let entity = self.entity;
        dropped.write_batch(self.movement.queue.drain_dropped().map(|reason| InputDropped { entity, reason }));
    }

    pub fn resync_teleport(&mut self) {
        self.pending.resync(&self.transform);
        self.movement.halt_at(self.transform.position);
    }
}

#[derive(SystemParam)]
pub struct MovementOutputs<'w> {
    pub corrections: MessageWriter<'w, MovementCorrection>,
    pub activity: MessageWriter<'w, PlayerInputReceived>,
    pub kicks: MessageWriter<'w, MovementKickRequest>,
    pub resyncs: MessageWriter<'w, ClientResyncRequest>,
    pub wear: MessageWriter<'w, ItemWearRequest>,
    pub dropped: MessageWriter<'w, InputDropped>,
    pub stepped: MessageWriter<'w, MovementStepped>,
}

pub struct StepEnvironment<'a> {
    pub config: &'a MovementConfig,
    pub limits: &'a LimitConfig,
    pub tick: i64,
    pub simulator: &'a dyn MovementSimulator,
    pub world: Option<(&'a dyn DimensionAccess, &'a BlockRegistry)>,
    pub moving: Option<&'a MovingShapes>,
    pub collidables: &'a [super::world::CollidableBox],
}

pub trait MovementStrategy: Send + Sync {
    fn ingest(&self, subject: &mut MovementSubjectItem<'_, '_>, input: MovementInput);

    fn advance(&self, subject: &mut MovementSubjectItem<'_, '_>, environment: &StepEnvironment<'_>, outputs: &mut MovementOutputs<'_>);
}

pub fn apply_input_flags(flags: &mut Mut<PlayerFlags>, input: &InputFlags) {
    let mut next = **flags;
    next.apply_input(input);
    flags.set_if_neq(next);
}

pub fn is_valid_input(input: &MovementInput) -> bool {
    is_valid_movement(input.eye_position, input.rotation) && input.move_vector.is_finite() && input.analog_move_vector.is_finite() && input.delta.is_finite()
}

pub fn sanitized_input(mut input: MovementInput) -> MovementInput {
    input.move_vector = input.move_vector.clamp(Vec2::NEG_ONE, Vec2::ONE);
    input
}

fn is_valid_movement(position: Vec3, rotation: Vec2) -> bool {
    position.is_finite() && rotation.is_finite() && position.x.abs() < MAX_HORIZONTAL_POSITION && position.z.abs() < MAX_HORIZONTAL_POSITION && position.y.abs() < MAX_VERTICAL_POSITION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_movement() {
        assert!(is_valid_movement(Vec3::new(10., 64., -300.), Vec2::new(12., 270.)));
    }

    fn input(move_vector: Vec2, delta: Vec3) -> MovementInput {
        MovementInput {
            eye_position: Vec3::new(0., 64., 0.),
            rotation: Vec2::ZERO,
            move_vector,
            analog_move_vector: Vec2::ZERO,
            delta,
            tick: 0,
            flags: InputFlags::default(),
        }
    }

    #[test]
    fn rejects_non_finite_move_vectors_and_deltas() {
        assert!(is_valid_input(&input(Vec2::new(0., 1.), Vec3::ZERO)));
        assert!(!is_valid_input(&input(Vec2::new(f32::NAN, 0.), Vec3::ZERO)));
        assert!(!is_valid_input(&input(Vec2::new(0., f32::INFINITY), Vec3::ZERO)));
        assert!(!is_valid_input(&input(Vec2::ZERO, Vec3::new(0., f32::NAN, 0.))));
    }

    #[test]
    fn oversized_move_vectors_are_clamped() {
        assert_eq!(sanitized_input(input(Vec2::new(50., -3.), Vec3::ZERO)).move_vector, Vec2::new(1., -1.));
    }

    #[test]
    fn rejects_non_finite_values() {
        assert!(!is_valid_movement(Vec3::new(f32::NAN, 64., 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., f32::INFINITY, 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::ZERO, Vec2::new(0., f32::NAN)));
    }

    #[test]
    fn rejects_out_of_range_positions() {
        assert!(!is_valid_movement(Vec3::new(3.0e7, 64., 0.), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., 64., -3.5e7), Vec2::ZERO));
        assert!(!is_valid_movement(Vec3::new(0., 5000., 0.), Vec2::ZERO));
    }
}
