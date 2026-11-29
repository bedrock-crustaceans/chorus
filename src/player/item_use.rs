use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseKind {
    Start,
    Release,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUseMessage {
    pub entity: Entity,
    pub kind: ItemUseKind,
}
