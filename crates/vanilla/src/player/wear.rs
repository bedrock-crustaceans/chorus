use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::durability::{Wear, wear};
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::player::ArmorChanged;
use crate::player::combat::armor_stats;
use crate::player::elytra::{GlideTime, grant_glide, is_elytra, wear_elytra};
use crate::player::equip::equip_from_hand;
use crate::player::health::{DamageDealt, DamageSource, DamageStage};
use crate::player::movement::MovementAbilitySystems;
use crate::player::powder_snow::{grant_mob_powder_snow_walking, grant_powder_snow_walking};
use crate::player::tool::ToolKind;
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageCursor, MessageReader, MessageWriter, Messages};
use bevy_ecs::prelude::{Local, Query, Res, World};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub use chorus_game::player::wear::*;

const SOUND_ITEM_BREAK: &str = "item.break";
const NO_SOUND_DATA: i32 = -1;
const ARMOR_DAMAGE_DIVISOR: i32 = 4;

pub struct ArmorPlugin;

impl Plugin for ArmorPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, GlideTime>();
        app.insert_resource(crate::player::combat::vanilla::vanilla_fire_rules());
        app.add_message::<ItemWearRequest>()
            .add_systems(crate::schedule::Receive, (grant_glide, grant_powder_snow_walking).in_set(MovementAbilitySystems))
            .add_systems(crate::schedule::Players, (grant_glide, grant_powder_snow_walking).in_set(MovementAbilitySystems))
            .add_systems(crate::schedule::Players, equip_from_hand.in_set(crate::schedule::PlayerStage::Act))
            .add_systems(
                crate::schedule::Actors,
                (
                    wear_armor.in_set(DamageStage::Done),
                    play_equip_sounds.in_set(crate::schedule::ActorStage::Tick),
                    grant_mob_powder_snow_walking.in_set(crate::schedule::ActorStage::Tick),
                    (wear_elytra, apply_item_wear).chain().in_set(crate::schedule::ActorStage::Sync).before(crate::schedule::SyncSystems),
                ),
            );
    }
}

pub fn play_equip_sounds(mut changes: MessageReader<ArmorChanged>, items: Res<ItemRegistry>, wearers: Query<(&Transform, &DimensionId)>, mut sounds: MessageWriter<LevelSoundRequest>) {
    for change in changes.read() {
        let Some(name) = items
            .armor(change.stack.id)
            .and_then(|armor| armor.equip_sound)
            .map(|sound| sound.0)
            .filter(|_| !change.stack.is_empty())
        else {
            continue;
        };
        let Ok((transform, dimension)) = wearers.get(change.entity) else { continue };
        sounds.write(LevelSoundRequest {
            dimension: *dimension,
            name: name.into(),
            position: transform.position,
            data: NO_SOUND_DATA,
            source: None,
        });
    }
}

pub fn attack_wear(kind: ToolKind) -> i32 {
    match kind {
        ToolKind::Sword => 1,
        ToolKind::Shears => 0,
        _ => 2,
    }
}

pub fn armor_wear(incoming: f32) -> i32 {
    (incoming as i32 / ARMOR_DAMAGE_DIVISOR).max(1)
}

pub fn wears_armor(source: DamageSource) -> bool {
    matches!(
        source,
        DamageSource::Generic | DamageSource::Player(_) | DamageSource::Mob(_) | DamageSource::MaceSmash(_) | DamageSource::Explosion(_)
    )
}

pub fn wear_armor(mut dealt: MessageReader<DamageDealt>, players: Query<&PlayerInventory>, items: Res<ItemRegistry>, mut writer: MessageWriter<ItemWearRequest>) {
    for message in dealt.read() {
        if !wears_armor(message.source) {
            continue;
        }
        let Ok(inventory) = players.get(message.entity) else { continue };
        for (slot, stack) in inventory.armor().slots().iter().enumerate() {
            let protective = armor_stats(&items, stack).0 > 0;
            if !stack.is_empty() && protective && items.max_durability(stack.id).is_some() {
                writer.write(ItemWearRequest {
                    entity: message.entity,
                    target: WearTarget::Armor(slot),
                    amount: armor_wear(message.incoming),
                });
            }
        }
    }
}

pub fn apply_item_wear(world: &mut World, mut cursor: Local<MessageCursor<ItemWearRequest>>) {
    let pending: Vec<ItemWearRequest> = cursor.read(world.resource::<Messages<ItemWearRequest>>()).copied().collect();
    for message in pending {
        let Some((stack, max, glider)) = worn_stack(world, &message) else { continue };
        let Some(amount) = review_wear(world, message.entity, Some(message.target), stack.clone(), message.amount) else {
            continue;
        };
        apply_wear(world, &message, stack, max, glider, amount);
    }
}

fn worn_stack(world: &World, message: &ItemWearRequest) -> Option<(ItemStack, i32, bool)> {
    let inventory = world.get::<PlayerInventory>(message.entity)?;
    let (WearTarget::Main(slot) | WearTarget::Offhand(slot) | WearTarget::Armor(slot)) = message.target;
    let storage = match message.target {
        WearTarget::Main(_) => inventory.main(),
        WearTarget::Offhand(_) => inventory.offhand(),
        WearTarget::Armor(_) => inventory.armor(),
    };
    let stack = storage.get(slot).filter(|stack| !stack.is_empty())?.clone();
    let items = world.resource::<ItemRegistry>();
    let max = items.max_durability(stack.id)?;
    let glider = is_elytra(&stack, items);
    Some((stack, max, glider))
}

fn apply_wear(world: &mut World, message: &ItemWearRequest, mut stack: ItemStack, max: i32, glider: bool, amount: i32) {
    let (WearTarget::Main(slot) | WearTarget::Offhand(slot) | WearTarget::Armor(slot)) = message.target;
    let outcome = wear(&mut stack, max, amount, &mut |bound| rand::random_range(0..bound));
    let replacement = match outcome {
        Wear::Unchanged => return,
        Wear::Worn => stack,
        Wear::Broken if glider => {
            stack.edit_data(|data| data.damage = max - 1);
            stack
        }
        Wear::Broken => ItemStack::air(),
    };
    let broke = replacement.is_empty();
    let Some(mut inventory) = world.get_mut::<PlayerInventory>(message.entity) else { return };
    match message.target {
        WearTarget::Main(_) => inventory.main_mut().set(slot, replacement),
        WearTarget::Offhand(_) => inventory.offhand_mut().set(slot, replacement),
        WearTarget::Armor(_) => inventory.armor_mut().set(slot, replacement),
    };
    if !broke {
        return;
    }
    let (Some(transform), Some(dimension)) = (world.get::<Transform>(message.entity), world.get::<DimensionId>(message.entity)) else {
        return;
    };
    let sound = LevelSoundRequest {
        dimension: *dimension,
        name: SOUND_ITEM_BREAK.into(),
        position: transform.position,
        data: 0,
        source: None,
    };
    world.write_message(sound);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::prelude::On;
    use bevy_ecs::system::RunSystemOnce;

    fn registry() -> ItemRegistry {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.remove_resource::<ItemRegistry>().unwrap()
    }

    fn worn_world(cancel: bool) -> (World, Entity, i16) {
        let items = registry();
        let sword = items.get("minecraft:iron_sword").unwrap();
        let mut world = World::new();
        world.insert_resource(items);
        world.init_resource::<Messages<ItemWearRequest>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        if cancel {
            world.add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
        }
        let mut inventory = PlayerInventory::default();
        let stack = ItemStack {
            id: sword,
            count: 1,
            ..ItemStack::default()
        };
        inventory.main_mut().set(0, stack.clone());
        inventory.offhand_mut().set(0, stack.clone());
        inventory.armor_mut().set(0, stack);
        inventory.clean();
        let player = world.spawn((inventory, Transform::default(), DimensionId::default())).id();
        (world, player, sword)
    }

    fn wear_all_targets(world: &mut World, player: Entity) {
        for target in [WearTarget::Main(0), WearTarget::Offhand(0), WearTarget::Armor(0)] {
            world.write_message(ItemWearRequest { entity: player, target, amount: 1 });
        }
        world.run_system_once(apply_item_wear).unwrap();
    }

    #[test]
    fn uncancelled_wear_damages_every_target() {
        let (mut world, player, _) = worn_world(false);
        wear_all_targets(&mut world, player);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        assert_eq!(inventory.main().get(0).unwrap().damage(), 1);
        assert_eq!(inventory.offhand().get(0).unwrap().damage(), 1);
        assert_eq!(inventory.armor().get(0).unwrap().damage(), 1);
    }

    #[test]
    fn cancelled_wear_leaves_every_target_undamaged_and_resends_the_slots() {
        let (mut world, player, _) = worn_world(true);
        wear_all_targets(&mut world, player);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        assert_eq!(inventory.main().get(0).unwrap().damage(), 0);
        assert_eq!(inventory.offhand().get(0).unwrap().damage(), 0);
        assert_eq!(inventory.armor().get(0).unwrap().damage(), 0);
        assert!(inventory.main().dirty_slots().contains(&0));
        assert!(inventory.offhand().dirty_slots().contains(&0));
        assert!(inventory.armor().dirty_slots().contains(&0));
    }

    #[test]
    fn a_breaking_wear_removes_the_item_and_plays_the_break_sound() {
        let (mut world, player, _) = worn_world(false);
        world.write_message(ItemWearRequest {
            entity: player,
            target: WearTarget::Main(0),
            amount: 10_000,
        });
        world.run_system_once(apply_item_wear).unwrap();
        assert!(world.get::<PlayerInventory>(player).unwrap().main().get(0).unwrap().is_empty());
        assert_eq!(world.resource::<Messages<LevelSoundRequest>>().len(), 1);
    }

    #[test]
    fn swords_cost_two_on_blocks_and_one_in_combat() {
        assert_eq!(block_break_wear(ToolKind::Sword), 2);
        assert_eq!(block_break_wear(ToolKind::Pickaxe), 1);
        assert_eq!(attack_wear(ToolKind::Sword), 1);
        assert_eq!(attack_wear(ToolKind::Axe), 2);
        assert_eq!(attack_wear(ToolKind::Shears), 0);
    }

    #[test]
    fn armor_takes_a_quarter_of_the_damage_but_at_least_one() {
        assert_eq!(armor_wear(1.0), 1);
        assert_eq!(armor_wear(3.9), 1);
        assert_eq!(armor_wear(8.0), 2);
        assert_eq!(armor_wear(20.0), 5);
    }

    #[test]
    fn only_combat_style_damage_wears_armor() {
        assert!(wears_armor(DamageSource::Generic));
        assert!(wears_armor(DamageSource::Explosion(None)));
        assert!(wears_armor(DamageSource::Mob(Entity::PLACEHOLDER)));
        assert!(!wears_armor(DamageSource::Void));
        assert!(!wears_armor(DamageSource::Fall));
        assert!(!wears_armor(DamageSource::Starvation));
    }
}
