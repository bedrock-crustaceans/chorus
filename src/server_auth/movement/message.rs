use crate::movement::{Discrepancy, MovementInput, ReportedState};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use glam::Vec3;

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementInputMessage {
    pub entity: Entity,
    pub input: MovementInput,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ClientReportMessage {
    pub entity: Entity,
    pub report: ReportedState,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementCorrectionMessage {
    pub entity: Entity,
    pub eye_position: Vec3,
    pub velocity: Vec3,
    pub on_ground: bool,
    pub tick: u64,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ClientResyncMessage {
    pub entity: Entity,
    pub discrepancy: Discrepancy,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MovementKickMessage {
    pub entity: Entity,
}
