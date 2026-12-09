use super::stack_request::{Applied, Container, SlotAddress, StackAction};
use crate::item::item_stack::ItemStack;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Entity, EntityEvent};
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

#[derive(Clone, Debug)]
pub struct SlotSnapshot {
    pub address: SlotAddress,
    pub stack: ItemStack,
    pub stack_id: i32,
}

#[derive(Message, Clone, Debug)]
pub struct InventoryResolved {
    pub entity: Entity,
    pub tag: RequestTag,
    pub outcome: InventoryOutcome,
    pub slots: Vec<SlotSnapshot>,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct InventoryRequestAttempt {
    #[event_target]
    pub viewer: Entity,
    pub window: Option<Entity>,
    pub actions: Vec<StackAction>,
    pub(crate) cancelled: Option<Option<String>>,
}

crate::request::attempt!(InventoryRequestAttempt);

impl InventoryRequestAttempt {
    pub fn slots(&self) -> impl Iterator<Item = SlotAddress> + '_ {
        self.actions.iter().flat_map(StackAction::slots)
    }

    pub fn window_slots(&self) -> Vec<usize> {
        let mut slots: Vec<usize> = self.slots().filter(|address| address.container == Container::Open).map(|address| address.slot).collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    pub fn touches_window(&self) -> bool {
        self.slots().any(|address| address.container == Container::Open)
    }
}
