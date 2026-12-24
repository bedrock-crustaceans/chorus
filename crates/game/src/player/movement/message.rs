use crate::movement::{Discrepancy, MovementInput, ReportedState};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use glam::{Vec2, Vec3};

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementInputReceived {
    pub entity: Entity,
    pub input: MovementInput,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ClientReported {
    pub entity: Entity,
    pub report: ReportedState,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementCorrection {
    pub entity: Entity,
    pub eye_position: Vec3,
    pub velocity: Vec3,
    pub rotation: Vec2,
    pub on_ground: bool,
    pub tick: u64,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ForcedMoveRequest {
    pub entity: Entity,
    pub eye_position: Vec3,
    pub rotation: Vec2,
    pub on_ground: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ClientResyncRequest {
    pub entity: Entity,
    pub discrepancy: Discrepancy,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerTeleported {
    pub entity: Entity,
    pub eye_position: Vec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct TeleportAcknowledged {
    pub entity: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputDropReason {
    Stale,
    Overflow,
    TickReset,
    TeleportPending,
    Loading,
    Invalid,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct InputDropped {
    pub entity: Entity,
    pub reason: InputDropReason,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementStepped {
    pub entity: Entity,
    pub tick: u64,
    pub claimed_feet: Option<Vec3>,
    pub server_feet: Vec3,
    pub eye_position: Vec3,
    /// What the server simulated. The velocity it moves the player with adds `client_velocity`, the damped rest of accepted and nudged claims; a rest below 0.0001 is not split off.
    pub velocity: Vec3,
    pub client_velocity: Vec3,
    pub accepted_offset: Vec3,
    pub on_ground: bool,
    pub corrected: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct KnockbackApplied {
    pub entity: Entity,
    pub velocity: Vec3,
    pub tick: u64,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementKickRequest {
    pub entity: Entity,
}
