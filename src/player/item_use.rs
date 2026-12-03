use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseKind {
    Start,
    Release,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUseOnBlockMessage {
    pub entity: Entity,
    pub item: i16,
    pub slot: u8,
    pub position: IVec3,
    pub face: i32,
    pub click: Vec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ConsumingReportedMessage {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemConsumingMessage {
    pub entity: Entity,
    pub item: i16,
    pub meta: u32,
    pub audience: crate::actor::viewers::Audience,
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
