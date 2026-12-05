use crate::actor::locomotion::MobMovement;
use crate::actor::storage::ActorIdentifier;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::player::movement::MovementAbilities;
use crate::player::movement::locomotion::FEET_ARMOR_SLOT;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Added, Changed, Commands, Entity, Or, Query, Res, With};

const LEATHER_BOOTS: &str = "minecraft:leather_boots";
const STANDING_KINDS: [&str; 4] = ["minecraft:endermite", "minecraft:fox", "minecraft:rabbit", "minecraft:silverfish"];

pub fn walks_on_powder_snow(stack: &ItemStack, items: &ItemRegistry) -> bool {
    !stack.is_empty() && items.identifier(stack.id) == Some(LEATHER_BOOTS)
}

pub fn grant_powder_snow_walking(items: Res<ItemRegistry>, mut players: Query<(&PlayerInventory, &mut MovementAbilities), Or<(Changed<PlayerInventory>, Added<MovementAbilities>)>>) {
    for (inventory, mut abilities) in &mut players {
        let walks = inventory.armor().slots().get(FEET_ARMOR_SLOT).is_some_and(|stack| walks_on_powder_snow(stack, &items));
        if abilities.walks_on_powder_snow != walks {
            abilities.walks_on_powder_snow = walks;
        }
    }
}

pub fn stands_on_powder_snow(identifier: &str) -> bool {
    STANDING_KINDS.contains(&identifier)
}

pub fn grant_mob_powder_snow_walking(mut commands: Commands, mobs: Query<(Entity, &ActorIdentifier), (Added<ActorIdentifier>, With<MobMovement>)>) {
    for (entity, identifier) in &mobs {
        if stands_on_powder_snow(identifier.0) {
            commands.entity(entity).insert(MovementAbilities {
                walks_on_powder_snow: true,
                ..MovementAbilities::default()
            });
        }
    }
}
