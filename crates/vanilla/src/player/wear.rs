use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::durability::{Wear, wear};
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::player::combat::armor_stats;
use crate::player::elytra::{GlideTime, grant_glide, wear_elytra};
use crate::player::ArmorChanged;
use crate::player::health::{DamageDealt, DamageSource, DamageStage};
use crate::player::movement::MovementAbilitySystems;
use crate::player::powder_snow::{grant_mob_powder_snow_walking, grant_powder_snow_walking};
use crate::player::tool::ToolKind;
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res};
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
            .add_message::<ItemWorn>()
            .add_systems(crate::schedule::Receive, (grant_glide, grant_powder_snow_walking).in_set(MovementAbilitySystems))
            .add_systems(crate::schedule::Players, (grant_glide, grant_powder_snow_walking).in_set(MovementAbilitySystems))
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

pub fn play_equip_sounds(
    mut changes: MessageReader<ArmorChanged>,
    items: Res<ItemRegistry>,
    wearers: Query<(&Transform, &DimensionId)>,
    mut sounds: MessageWriter<LevelSoundRequest>,
) {
    for change in changes.read() {
        let Some(name) = items.armor(change.stack.id).and_then(|armor| armor.equip_sound).map(|sound| sound.0).filter(|_| !change.stack.is_empty()) else {
            continue;
        };
        let Ok((transform, dimension)) = wearers.get(change.entity) else { continue };
        sounds.write(LevelSoundRequest {
            dimension: *dimension,
            name,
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

pub fn apply_item_wear(
    mut messages: MessageReader<ItemWearRequest>,
    mut players: Query<(&mut PlayerInventory, &Transform, &DimensionId)>,
    items: Res<ItemRegistry>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut worn: MessageWriter<ItemWorn>,
) {
    for message in messages.read() {
        let Ok((mut inventory, transform, dimension)) = players.get_mut(message.entity) else {
            continue;
        };
        let (WearTarget::Main(slot) | WearTarget::Offhand(slot) | WearTarget::Armor(slot)) = message.target;
        let inventory = &mut *inventory;
        let storage = match message.target {
            WearTarget::Main(_) => inventory.main_mut(),
            WearTarget::Offhand(_) => inventory.offhand_mut(),
            WearTarget::Armor(_) => inventory.armor_mut(),
        };
        let Some(mut stack) = storage.get(slot).cloned().filter(|stack| !stack.is_empty()) else {
            continue;
        };
        let Some(max) = items.max_durability(stack.id) else { continue };

        match wear(&mut stack, max, message.amount, &mut |bound| rand::random_range(0..bound)) {
            Wear::Unchanged => continue,
            Wear::Worn => {
                storage.set(slot, stack);
            }
            Wear::Broken => {
                storage.set(slot, ItemStack::air());
                sounds.write(LevelSoundRequest {
                    dimension: *dimension,
                    name: SOUND_ITEM_BREAK,
                    position: transform.position,
                    data: 0,
                    source: None,
                });
            }
        }

        worn.write(ItemWorn {
            entity: message.entity,
            target: message.target,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;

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
