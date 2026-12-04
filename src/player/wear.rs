use crate::entity::components::transform::Transform;
use crate::item::durability::{Wear, wear};
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundMessage};
use crate::player::combat::armor_stats;
use crate::player::health::{DamageDealtMessage, DamageSource, DamageStage};
use crate::player::tool::{Tool, ToolKind};
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::inventory::PlayerInventory;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Query, Res};
use bevy_ecs::schedule::IntoScheduleConfigs;

const SOUND_ITEM_BREAK: &str = "item.break";
const ARMOR_DAMAGE_DIVISOR: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearTarget {
    Main(usize),
    Offhand(usize),
    Armor(usize),
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemWearMessage {
    pub entity: Entity,
    pub target: WearTarget,
    pub amount: i32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemWornMessage {
    pub entity: Entity,
    pub target: WearTarget,
}

pub struct WearPlugin;

impl Plugin for WearPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ItemWearMessage>().add_message::<ItemWornMessage>().add_systems(
            crate::schedule::Actors,
            (
                wear_armor.in_set(DamageStage::Done),
                apply_item_wear.in_set(crate::schedule::ActorStage::Sync).before(crate::schedule::SyncSystems),
            ),
        );
    }
}

pub fn block_break_wear(kind: ToolKind) -> i32 {
    if kind == ToolKind::Sword { 2 } else { 1 }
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
    matches!(source, DamageSource::Generic | DamageSource::Player(_) | DamageSource::Mob(_) | DamageSource::MaceSmash(_))
}

pub fn held_wear(entity: Entity, inventory: &PlayerInventory, items: &ItemRegistry, amount_for: impl Fn(ToolKind) -> i32) -> Option<ItemWearMessage> {
    let held = inventory.held_item();
    if held.is_empty() {
        return None;
    }
    let tool = items.identifier(held.id).and_then(Tool::from_item)?;
    let amount = amount_for(tool.kind);
    (amount > 0).then_some(ItemWearMessage {
        entity,
        target: WearTarget::Main(inventory.held_slot() as usize),
        amount,
    })
}

pub fn wear_armor(mut dealt: MessageReader<DamageDealtMessage>, players: Query<&PlayerInventory>, items: Res<ItemRegistry>, mut writer: MessageWriter<ItemWearMessage>) {
    for message in dealt.read() {
        if !wears_armor(message.source) {
            continue;
        }
        let Ok(inventory) = players.get(message.entity) else { continue };
        for (slot, stack) in inventory.armor().slots().iter().enumerate() {
            let protective = armor_stats(&items, stack).0 > 0;
            if !stack.is_empty() && protective && items.max_durability(stack.id).is_some() {
                writer.write(ItemWearMessage {
                    entity: message.entity,
                    target: WearTarget::Armor(slot),
                    amount: armor_wear(message.incoming),
                });
            }
        }
    }
}

pub fn apply_item_wear(
    mut messages: MessageReader<ItemWearMessage>,
    mut players: Query<(&mut PlayerInventory, &Transform, &DimensionId)>,
    items: Res<ItemRegistry>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut worn: MessageWriter<ItemWornMessage>,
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
                sounds.write(LevelSoundMessage {
                    dimension_id: dimension.0,
                    name: SOUND_ITEM_BREAK,
                    position: transform.position,
                    data: 0,
                });
            }
        }

        worn.write(ItemWornMessage {
            entity: message.entity,
            target: message.target,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(wears_armor(DamageSource::Mob(Entity::PLACEHOLDER)));
        assert!(!wears_armor(DamageSource::Void));
        assert!(!wears_armor(DamageSource::Fall));
        assert!(!wears_armor(DamageSource::Starvation));
    }
}
