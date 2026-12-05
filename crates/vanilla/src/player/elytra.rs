use crate::inventory::PlayerInventory;
use crate::item::durability::{Wear, wear};
use crate::item::item_stack::ItemStack;
use crate::player::PlayerFlags;
use crate::player::movement::MovementAbilities;
use crate::player::movement::locomotion::CHEST_ARMOR_SLOT;
use crate::player::wear::{ItemWorn, WearTarget};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Added, Changed, Component, Entity, Or, Query, Res};

const ELYTRA: &str = "minecraft:elytra";
const WEAR_INTERVAL: u32 = 20;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlideTime(pub u32);

pub fn is_elytra(stack: &ItemStack, items: &ItemRegistry) -> bool {
    !stack.is_empty() && items.identifier(stack.id) == Some(ELYTRA)
}

pub fn is_broken(stack: &ItemStack, max_durability: i32) -> bool {
    stack.damage() >= max_durability - 1
}

pub fn grants_glide(stack: &ItemStack, items: &ItemRegistry) -> bool {
    is_elytra(stack, items) && !items.max_durability(stack.id).is_some_and(|max| is_broken(stack, max))
}

pub fn grant_glide(items: Res<ItemRegistry>, mut players: Query<(&PlayerInventory, &mut MovementAbilities), Or<(Changed<PlayerInventory>, Added<MovementAbilities>)>>) {
    for (inventory, mut abilities) in &mut players {
        let can_glide = inventory.armor().slots().get(CHEST_ARMOR_SLOT).is_some_and(|stack| grants_glide(stack, &items));
        if abilities.can_glide != can_glide {
            abilities.can_glide = can_glide;
        }
    }
}

pub fn glide_wear(stack: &ItemStack, max_durability: i32, roll: &mut dyn FnMut(u32) -> u32) -> Option<ItemStack> {
    let mut worn = stack.clone();
    match wear(&mut worn, max_durability, 1, roll) {
        Wear::Unchanged => None,
        Wear::Worn => Some(worn),
        Wear::Broken => {
            worn.edit_data(|data| data.damage = max_durability - 1);
            Some(worn)
        }
    }
}

pub fn wear_elytra(items: Res<ItemRegistry>, mut players: Query<(Entity, &PlayerFlags, &mut GlideTime, &mut PlayerInventory)>, mut worn: MessageWriter<ItemWorn>) {
    for (entity, flags, mut time, mut inventory) in &mut players {
        if !flags.gliding {
            if time.0 != 0 {
                time.0 = 0;
            }
            continue;
        }
        time.0 += 1;
        if time.0 % WEAR_INTERVAL != 0 {
            continue;
        }
        let Some(stack) = inventory.armor().slots().get(CHEST_ARMOR_SLOT).filter(|stack| is_elytra(stack, &items)) else {
            continue;
        };
        let Some(max) = items.max_durability(stack.id) else { continue };
        if is_broken(stack, max) {
            continue;
        }
        let Some(stack) = glide_wear(stack, max, &mut |bound| rand::random_range(0..bound)) else {
            continue;
        };
        inventory.armor_mut().set(CHEST_ARMOR_SLOT, stack);
        worn.write(ItemWorn {
            entity,
            target: WearTarget::Armor(CHEST_ARMOR_SLOT),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elytra(damage: i32) -> ItemStack {
        let mut stack = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        stack.edit_data(|data| data.damage = damage);
        stack
    }

    #[test]
    fn an_elytra_is_broken_one_point_short_of_its_durability() {
        assert!(!is_broken(&elytra(430), 432));
        assert!(is_broken(&elytra(431), 432));
    }

    #[test]
    fn glide_wear_stops_at_broken_instead_of_destroying_the_elytra() {
        assert_eq!(glide_wear(&elytra(10), 432, &mut |_| 0).map(|stack| stack.damage()), Some(11));
        assert_eq!(glide_wear(&elytra(431), 432, &mut |_| 0).map(|stack| stack.damage()), Some(431));
    }
}
