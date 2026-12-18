use crate::level::DimensionId;
use bevy_ecs::message::Message;
use glam::{IVec3, Vec3};

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BlockStruck {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub point: Vec3,
    pub lingers: bool,
}
