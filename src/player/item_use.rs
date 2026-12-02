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
    pub item: i16,
    pub slot: u8,
    pub held_ticks: Option<u32>,
}

impl ItemUseMessage {
    pub fn start(entity: Entity, item: i16, slot: u8) -> Self {
        Self {
            entity,
            kind: ItemUseKind::Start,
            item,
            slot,
            held_ticks: None,
        }
    }

    pub fn release(entity: Entity, item: i16, slot: u8, held_ticks: Option<u32>) -> Self {
        Self {
            entity,
            kind: ItemUseKind::Release,
            item,
            slot,
            held_ticks,
        }
    }
}
