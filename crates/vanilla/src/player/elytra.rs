use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::player::PlayerFlags;
use crate::player::movement::MovementAbilities;
use crate::player::movement::locomotion::CHEST_ARMOR_SLOT;
use crate::player::wear::{ItemWearRequest, WearTarget};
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

pub fn wear_elytra(items: Res<ItemRegistry>, mut players: Query<(Entity, &PlayerFlags, &mut GlideTime, &PlayerInventory)>, mut wear: MessageWriter<ItemWearRequest>) {
    for (entity, flags, mut time, inventory) in &mut players {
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
        wear.write(ItemWearRequest {
            entity,
            target: WearTarget::Armor(CHEST_ARMOR_SLOT),
            amount: 1,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LevelSoundRequest;
    use crate::player::wear::{ItemWearAttempt, apply_item_wear};
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::{On, World};
    use bevy_ecs::system::RunSystemOnce;

    fn gliding_world(cancel: bool) -> (World, Entity) {
        let mut registry_world = World::new();
        registry_world.run_system_once(ItemRegistry::init).unwrap();
        let items = registry_world.remove_resource::<ItemRegistry>().unwrap();
        let elytra_id = items.get(ELYTRA).unwrap();
        let mut world = World::new();
        world.insert_resource(items);
        world.init_resource::<Messages<ItemWearRequest>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        if cancel {
            world.add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
        }
        let mut inventory = PlayerInventory::default();
        inventory.armor_mut().set(
            CHEST_ARMOR_SLOT,
            ItemStack {
                id: elytra_id,
                count: 1,
                ..ItemStack::default()
            },
        );
        inventory.clean();
        let player = world
            .spawn((
                PlayerFlags {
                    gliding: true,
                    ..PlayerFlags::default()
                },
                GlideTime(WEAR_INTERVAL - 1),
                inventory,
                crate::entity::components::transform::Transform::default(),
                crate::level::DimensionId::default(),
            ))
            .id();
        (world, player)
    }

    fn glide_one_interval(world: &mut World) {
        world.run_system_once(wear_elytra).unwrap();
        world.run_system_once(apply_item_wear).unwrap();
    }

    #[test]
    fn gliding_wears_the_elytra_once_per_interval() {
        let (mut world, player) = gliding_world(false);
        glide_one_interval(&mut world);
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().armor().get(CHEST_ARMOR_SLOT).unwrap().damage(), 1);
    }

    #[test]
    fn a_cancelled_elytra_wear_keeps_it_undamaged_and_resends_the_slot() {
        let (mut world, player) = gliding_world(true);
        glide_one_interval(&mut world);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        assert_eq!(inventory.armor().get(CHEST_ARMOR_SLOT).unwrap().damage(), 0);
        assert!(inventory.armor().dirty_slots().contains(&CHEST_ARMOR_SLOT));
    }

    #[test]
    fn a_worn_out_elytra_stops_one_point_short_instead_of_breaking() {
        let (mut world, player) = gliding_world(false);
        let max = world
            .resource::<ItemRegistry>()
            .max_durability(world.get::<PlayerInventory>(player).unwrap().armor().get(CHEST_ARMOR_SLOT).unwrap().id)
            .unwrap();
        let mut stack = world.get::<PlayerInventory>(player).unwrap().armor().get(CHEST_ARMOR_SLOT).unwrap().clone();
        stack.edit_data(|data| data.damage = max - 2);
        world.get_mut::<PlayerInventory>(player).unwrap().armor_mut().set(CHEST_ARMOR_SLOT, stack);
        world.write_message(ItemWearRequest {
            entity: player,
            target: WearTarget::Armor(CHEST_ARMOR_SLOT),
            amount: 5,
        });
        world.run_system_once(apply_item_wear).unwrap();
        let stack = world.get::<PlayerInventory>(player).unwrap().armor().get(CHEST_ARMOR_SLOT).unwrap().clone();
        assert_eq!(stack.damage(), max - 1);
        assert!(!stack.is_empty());
    }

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
}
