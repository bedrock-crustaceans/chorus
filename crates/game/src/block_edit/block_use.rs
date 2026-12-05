use crate::level::DimensionId;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::IVec3;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockUsed {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub face: i32,
}
