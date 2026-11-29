use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::IVec3;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockUseMessage {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
    pub face: i32,
}
