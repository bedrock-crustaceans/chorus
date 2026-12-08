use super::stack_request::{Applied, StackAction};
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::IVec3;

pub type RequestTag = u64;

#[derive(Clone, Debug)]
pub enum InventoryRequest {
    SelectSlot { slot: u8 },
    PickBlock { position: IVec3 },
    Drop { slot: usize, amount: u16, randomly: bool },
    Stack { request_id: i32, actions: Vec<StackAction> },
}

#[derive(Message, Clone, Debug)]
pub struct InventoryRequested {
    pub entity: Entity,
    pub tag: RequestTag,
    pub request: InventoryRequest,
}

#[derive(Clone, Debug)]
pub enum InventoryOutcome {
    Applied(Applied),
    Rejected,
}

#[derive(Message, Clone, Debug)]
pub struct InventoryResolved {
    pub entity: Entity,
    pub tag: RequestTag,
    pub outcome: InventoryOutcome,
}
