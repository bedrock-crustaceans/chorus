use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::player::combat::armor_slot;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::*;
use std::collections::HashSet;

fn may_move(stack: &ItemStack) -> bool {
    stack.data.as_ref().is_none_or(|data| data.lock.allows_moving_slots())
}

/// The client puts armor on by itself when it is used from the hand and expects the same here.
pub fn equip_from_hand(mut used: MessageReader<ItemUsed>, items: Res<ItemRegistry>, mut players: Query<(&mut PlayerInventory, &Gamemode), Without<Dead>>) {
    let mut equipped = HashSet::new();
    for used in used.read() {
        if used.kind != ItemUseKind::Start {
            continue;
        }
        let Ok((mut inventory, gamemode)) = players.get_mut(used.entity) else {
            continue;
        };
        let held = inventory.held_item().clone();
        let Some(slot) = armor_slot(&items, &held) else {
            continue;
        };
        let worn = inventory.armor().get(slot).cloned().unwrap_or_default();
        if *gamemode == Gamemode::Spectator || held.id != used.item || held.count != 1 || !may_move(&held) || !may_move(&worn) || !equipped.insert(used.entity) {
            continue;
        }
        let hand = usize::from(inventory.held_slot());
        inventory.armor_mut().set(slot, held);
        inventory.main_mut().set(hand, worn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::{ItemData, ItemLock};
    use bevy_app::App;

    fn stack(app: &App, name: &str) -> ItemStack {
        ItemStack {
            id: app.world().resource::<ItemRegistry>().get(name).unwrap(),
            count: 1,
            ..ItemStack::default()
        }
    }

    fn rig(gamemode: Gamemode) -> (App, Entity) {
        let mut app = App::new();
        app.add_message::<ItemUsed>()
            .insert_resource(ItemRegistry::vanilla())
            .add_systems(crate::schedule::Players, equip_from_hand);
        let player = app.world_mut().spawn((PlayerInventory::default(), gamemode)).id();
        (app, player)
    }

    fn hold(app: &mut App, player: Entity, stack: ItemStack) {
        let mut inventory = app.world_mut().get_mut::<PlayerInventory>(player).unwrap();
        let slot = usize::from(inventory.held_slot());
        inventory.main_mut().set(slot, stack);
    }

    fn use_held(app: &mut App, player: Entity, times: usize) -> (ItemStack, [ItemStack; 4]) {
        let world = app.world_mut();
        let held = world.get::<PlayerInventory>(player).unwrap().held_item().id;
        for _ in 0..times {
            world.write_message(ItemUsed::start(player, held, 0));
        }
        world.run_schedule(crate::schedule::Players);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        (inventory.held_item().clone(), std::array::from_fn(|slot| inventory.armor().get(slot).unwrap().clone()))
    }

    #[test]
    fn a_used_piece_is_worn_and_the_one_worn_before_comes_back_to_the_hand() {
        let (mut app, player) = rig(Gamemode::Survival);
        let iron = stack(&app, "minecraft:iron_chestplate");
        let diamond = stack(&app, "minecraft:diamond_chestplate");
        hold(&mut app, player, iron.clone());
        let (hand, armor) = use_held(&mut app, player, 1);
        assert!(hand.is_empty());
        assert_eq!(armor[1], iron);
        hold(&mut app, player, diamond.clone());
        let (hand, armor) = use_held(&mut app, player, 1);
        assert_eq!((hand, armor[1].clone()), (iron, diamond));
    }

    #[test]
    fn one_click_reported_twice_swaps_once() {
        let (mut app, player) = rig(Gamemode::Survival);
        let worn = stack(&app, "minecraft:iron_boots").with_data(Some(ItemData::default().named("Worn")));
        let held = stack(&app, "minecraft:iron_boots");
        hold(&mut app, player, worn.clone());
        use_held(&mut app, player, 1);
        hold(&mut app, player, held.clone());
        let (hand, armor) = use_held(&mut app, player, 2);
        assert_eq!((hand, armor[3].clone()), (worn, held));
    }

    #[test]
    fn locked_armor_and_other_items_stay_where_they_are() {
        let (mut app, player) = rig(Gamemode::Survival);
        let locked = stack(&app, "minecraft:leather_helmet").with_data(Some(ItemData::default().locked(ItemLock::InSlot)));
        let helmet = stack(&app, "minecraft:iron_helmet");
        let stick = stack(&app, "minecraft:stick");
        for held in [locked.clone(), stick] {
            hold(&mut app, player, held.clone());
            let (hand, armor) = use_held(&mut app, player, 1);
            assert_eq!(hand, held);
            assert!(armor.iter().all(ItemStack::is_empty));
        }
        let mut inventory = app.world_mut().get_mut::<PlayerInventory>(player).unwrap();
        inventory.armor_mut().set(0, locked.clone());
        hold(&mut app, player, helmet.clone());
        let (hand, armor) = use_held(&mut app, player, 1);
        assert_eq!((hand, armor[0].clone()), (helmet, locked));
    }

    #[test]
    fn spectators_put_nothing_on() {
        let (mut app, player) = rig(Gamemode::Spectator);
        let boots = stack(&app, "minecraft:iron_boots");
        hold(&mut app, player, boots.clone());
        assert_eq!(use_held(&mut app, player, 1).0, boots);
    }
}
