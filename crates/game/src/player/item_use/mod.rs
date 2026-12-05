pub mod decode;
pub mod using;

use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseKind {
    Start,
    Release,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUsedOnBlock {
    pub entity: Entity,
    pub item: i16,
    pub slot: u8,
    pub position: IVec3,
    pub face: i32,
    pub click: Vec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ConsumingReported {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemConsuming {
    pub entity: Entity,
    pub item: i16,
    pub meta: u32,
    pub audience: crate::actor::viewers::Audience,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUsed {
    pub entity: Entity,
    pub kind: ItemUseKind,
    pub item: i16,
    pub slot: u8,
    pub held_ticks: Option<u32>,
}

impl ItemUsed {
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
