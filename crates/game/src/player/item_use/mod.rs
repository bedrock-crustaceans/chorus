pub mod decode;
pub mod using;

use crate::chat::PlayerTextRequest;
use crate::inventory::PlayerInventory;
use crate::inventory::net::send_held_item;
use crate::item::item_stack::ItemStack;
use crate::network::session::Session;
use bevy_ecs::message::{Message, MessageCursor, Messages};
use bevy_ecs::prelude::{Entity, EntityEvent, Local, World};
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
    pub sequence: u64,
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

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUseRequest(pub ItemUsed);

#[derive(EntityEvent, Clone, Debug)]
pub struct ItemUseAttempt {
    #[event_target]
    pub entity: Entity,
    pub kind: ItemUseKind,
    pub item: ItemStack,
    pub slot: u8,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(ItemUseAttempt);

impl ItemUseAttempt {
    pub fn new(entity: Entity, kind: ItemUseKind, item: ItemStack, slot: u8) -> Self {
        Self {
            entity,
            kind,
            item,
            slot,
            cancelled: None,
        }
    }
}

pub fn review_item_uses(world: &mut World, mut cursor: Local<MessageCursor<ItemUseRequest>>) {
    let requests: Vec<ItemUsed> = cursor.read(world.resource::<Messages<ItemUseRequest>>()).map(|request| request.0).collect();
    for used in requests {
        let Some(item) = world.get::<PlayerInventory>(used.entity).and_then(|inventory| inventory.main().get(usize::from(used.slot)).cloned()) else {
            continue;
        };
        let mut attempt = ItemUseAttempt::new(used.entity, used.kind, item, used.slot);
        world.trigger_ref(&mut attempt);
        let Some(reason) = attempt.cancelled else {
            world.write_message(used);
            continue;
        };
        let mut players = world.query::<(&mut Session, &PlayerInventory)>();
        if let Ok((mut session, inventory)) = players.get_mut(world, used.entity) {
            send_held_item(&mut session, inventory);
        }
        if let Some(text) = reason {
            world.write_message(PlayerTextRequest { entity: used.entity, text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::On;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn only_uses_no_observer_cancels_become_item_used() {
        let mut world = World::new();
        world.init_resource::<Messages<ItemUseRequest>>();
        world.init_resource::<Messages<ItemUsed>>();
        world.init_resource::<Messages<PlayerTextRequest>>();
        world.add_observer(|mut attempt: On<ItemUseAttempt>| {
            if attempt.item.id == 7 {
                attempt.cancel_with("no snowballs here");
            }
        });
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: 7,
                count: 4,
                ..ItemStack::default()
            },
        );
        inventory.main_mut().set(
            1,
            ItemStack {
                id: 9,
                count: 1,
                ..ItemStack::default()
            },
        );
        let player = world.spawn(inventory).id();
        world.write_message(ItemUseRequest(ItemUsed::start(player, 7, 0)));
        world.write_message(ItemUseRequest(ItemUsed::start(player, 9, 1)));
        world.run_system_once(review_item_uses).unwrap();
        let used: Vec<i16> = world.resource_mut::<Messages<ItemUsed>>().drain().map(|used| used.item).collect();
        assert_eq!(used, vec![9]);
        let texts: Vec<String> = world.resource_mut::<Messages<PlayerTextRequest>>().drain().map(|request| request.text).collect();
        assert_eq!(texts, vec!["no snowballs here".to_owned()]);
    }
}
