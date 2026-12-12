use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::player::tool::{Tool, ToolKind};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Entity, EntityEvent, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearTarget {
    Main(usize),
    Offhand(usize),
    Armor(usize),
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemWearRequest {
    pub entity: Entity,
    pub target: WearTarget,
    pub amount: i32,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct ItemWearAttempt {
    #[event_target]
    pub entity: Entity,
    pub target: Option<WearTarget>,
    pub item: ItemStack,
    pub amount: i32,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(ItemWearAttempt);

impl ItemWearAttempt {
    pub fn new(entity: Entity, target: Option<WearTarget>, item: ItemStack, amount: i32) -> Self {
        Self {
            entity,
            target,
            item,
            amount,
            cancelled: None,
        }
    }
}

pub fn review_wear(world: &mut World, entity: Entity, target: Option<WearTarget>, item: ItemStack, amount: i32) -> Option<i32> {
    let mut attempt = ItemWearAttempt::new(entity, target, item, amount);
    world.trigger_ref(&mut attempt);
    if attempt.is_cancelled() || attempt.amount <= 0 {
        if let Some(target) = target {
            resend_slot(world, entity, target);
        }
        return None;
    }
    Some(attempt.amount)
}

fn resend_slot(world: &mut World, entity: Entity, target: WearTarget) {
    let Some(mut inventory) = world.get_mut::<PlayerInventory>(entity) else { return };
    match target {
        WearTarget::Main(slot) => inventory.main_mut().resend(slot),
        WearTarget::Offhand(slot) => inventory.offhand_mut().resend(slot),
        WearTarget::Armor(slot) => inventory.armor_mut().resend(slot),
    }
}

pub fn block_break_wear(kind: ToolKind) -> i32 {
    if kind == ToolKind::Sword { 2 } else { 1 }
}

pub fn held_wear(entity: Entity, inventory: &PlayerInventory, items: &ItemRegistry, amount_for: impl Fn(ToolKind) -> i32) -> Option<ItemWearRequest> {
    let held = inventory.held_item();
    if held.is_empty() {
        return None;
    }
    let tool = items.identifier(held.id).and_then(Tool::from_item)?;
    let amount = amount_for(tool.kind);
    (amount > 0).then_some(ItemWearRequest {
        entity,
        target: WearTarget::Main(inventory.held_slot() as usize),
        amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::On;

    fn player(world: &mut World) -> Entity {
        let mut inventory = PlayerInventory::default();
        inventory.main_mut().set(
            2,
            ItemStack {
                id: 7,
                count: 1,
                ..ItemStack::default()
            },
        );
        inventory.clean();
        world.spawn(inventory).id()
    }

    #[test]
    fn an_uncancelled_wear_keeps_the_amount_and_leaves_the_inventory_slot_clean() {
        let mut world = World::new();
        let entity = player(&mut world);
        let item = world.get::<PlayerInventory>(entity).unwrap().main().get(2).unwrap().clone();
        assert_eq!(review_wear(&mut world, entity, Some(WearTarget::Main(2)), item, 3), Some(3));
        assert!(!world.get::<PlayerInventory>(entity).unwrap().is_dirty());
    }

    #[test]
    fn a_cancelled_wear_resends_the_inventory_slot() {
        let mut world = World::new();
        world.add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
        let entity = player(&mut world);
        let item = world.get::<PlayerInventory>(entity).unwrap().main().get(2).unwrap().clone();
        assert_eq!(review_wear(&mut world, entity, Some(WearTarget::Main(2)), item, 1), None);
        let inventory = world.get::<PlayerInventory>(entity).unwrap();
        assert!(inventory.main().dirty_slots().contains(&2));
    }

    #[test]
    fn a_cancelled_detached_wear_touches_no_inventory_slot() {
        let mut world = World::new();
        world.add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
        let entity = player(&mut world);
        assert_eq!(review_wear(&mut world, entity, None, ItemStack::default(), 1), None);
        assert!(!world.get::<PlayerInventory>(entity).unwrap().is_dirty());
    }

    #[test]
    fn observers_see_the_item_target_and_amount_of_a_wear() {
        let mut world = World::new();
        world.add_observer(|attempt: On<ItemWearAttempt>| {
            assert_eq!(attempt.target, Some(WearTarget::Armor(1)));
            assert_eq!(attempt.item.id, 7);
            assert_eq!(attempt.amount, 4);
        });
        let entity = player(&mut world);
        let item = ItemStack {
            id: 7,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(review_wear(&mut world, entity, Some(WearTarget::Armor(1)), item, 4), Some(4));
    }
}
