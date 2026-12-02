use crate::Tick;
use crate::actor::ai::AiRng;
use crate::actor::projectile::{Launcher, Launching, look_direction, rotated_offset};
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundMessage};
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::player::using::{ItemUseStageMessage, UseStage, start_item_use};
use crate::player::wear::{ItemWearMessage, WearTarget};
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::inventory::{InventoryChangedMessage, PlayerInventory};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Has, IntoScheduleConfigs, Query, Res, Resource, With};
use std::collections::HashMap;

const NO_SOUND_DATA: i32 = -1;
const NAME: &str = "Name";
const COUNT: &str = "Count";
const DAMAGE: &str = "Damage";
const USER_TAG: &str = "tag";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Multishot {
    pub enchantment: u16,
    pub count: u16,
    pub spread_degrees: f32,
}

#[derive(Clone, Debug)]
pub struct Charger {
    pub charged_key: &'static str,
    pub ammunition: Vec<i16>,
    pub launcher: Launcher,
    pub multishot: Option<Multishot>,
    pub fire_sound: &'static str,
    pub single_wear: i32,
    pub multishot_wear: i32,
}

impl Charger {
    pub fn loaded_count(&self, stack: &ItemStack) -> u16 {
        match self.multishot {
            Some(multishot) if stack.enchantment_level(multishot.enchantment) > 0 => multishot.count,
            _ => 1,
        }
    }

    pub fn shot_angles(&self, count: u16) -> Vec<f32> {
        let spread = self.multishot.map_or(0.0, |multishot| multishot.spread_degrees);
        match count {
            0 => Vec::new(),
            1 => vec![0.0],
            count => (0..count).map(|index| f32::from(index) * spread - spread).collect(),
        }
    }

    pub fn wear(&self, count: u16) -> i32 {
        if count > 1 { self.multishot_wear } else { self.single_wear }
    }

    pub fn is_charged(&self, stack: &ItemStack) -> bool {
        self.charged_tag(stack).is_some()
    }

    fn charged_tag<'a>(&self, stack: &'a ItemStack) -> Option<&'a nbtx::Compound> {
        let Some(nbtx::Value::Compound(extra)) = stack.data.as_ref().and_then(|data| data.extra.as_ref()) else {
            return None;
        };
        match extra.get(self.charged_key.as_bytes()) {
            Some(nbtx::Value::Compound(tag)) => Some(tag),
            _ => None,
        }
    }

    pub fn charged_item(&self, items: &ItemRegistry, stack: &ItemStack) -> Option<ItemStack> {
        let tag = self.charged_tag(stack)?;
        let Some(nbtx::Value::String(name)) = tag.get(NAME.as_bytes()) else { return None };
        let id = items.get(&name.to_string())?;
        let count = match tag.get(COUNT.as_bytes()) {
            Some(nbtx::Value::Byte(count)) => (*count).max(1) as u16,
            _ => 1,
        };
        let meta = match tag.get(DAMAGE.as_bytes()) {
            Some(nbtx::Value::Short(meta)) => (*meta).max(0) as u32,
            _ => 0,
        };
        let mut stack = ItemStack {
            id,
            count,
            meta,
            ..ItemStack::default()
        };
        if let Some(nbtx::Value::Compound(user_tag)) = tag.get(USER_TAG.as_bytes()) {
            stack.edit_data(|data| data.extra = Some(nbtx::Value::Compound(user_tag.clone())));
        }
        Some(stack)
    }

    pub fn load(&self, items: &ItemRegistry, stack: &mut ItemStack, ammunition: &ItemStack, count: u16) {
        let Some(name) = items.identifier(ammunition.id) else { return };
        let mut tag = nbtx::Compound::new();
        tag.insert(NAME.into(), nbtx::Value::String(name.into()));
        tag.insert(COUNT.into(), nbtx::Value::Byte(count.min(i8::MAX as u16) as i8));
        tag.insert(DAMAGE.into(), nbtx::Value::Short(ammunition.meta as i16));
        if let Some(nbtx::Value::Compound(user_tag)) = ammunition.data.as_ref().and_then(|data| data.extra.clone()) {
            tag.insert(USER_TAG.into(), nbtx::Value::Compound(user_tag));
        }
        let key = self.charged_key;
        stack.edit_data(|data| {
            let mut extra = match data.extra.take() {
                Some(nbtx::Value::Compound(extra)) => extra,
                _ => nbtx::Compound::new(),
            };
            extra.insert(key.into(), nbtx::Value::Compound(tag));
            data.extra = Some(nbtx::Value::Compound(extra));
        });
    }

    pub fn unload(&self, stack: &mut ItemStack) {
        let key = self.charged_key;
        stack.edit_data(|data| {
            if let Some(nbtx::Value::Compound(extra)) = data.extra.as_mut() {
                extra.shift_remove(key.as_bytes());
                if extra.is_empty() {
                    data.extra = None;
                }
            }
        });
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct Chargers(pub HashMap<i16, Charger>);

#[derive(Message, Clone, Copy, Debug)]
pub struct ChargeFinishedMessage {
    pub entity: Entity,
}

fn find_ammunition(inventory: &PlayerInventory, charger: &Charger) -> Option<(AmmunitionSlot, ItemStack)> {
    let carries = |stack: &ItemStack| !stack.is_empty() && charger.ammunition.contains(&stack.id);
    if let Some(stack) = inventory.offhand().get(0).filter(|stack| carries(stack)) {
        return Some((AmmunitionSlot::Offhand, stack.clone()));
    }
    inventory
        .main()
        .slots()
        .iter()
        .enumerate()
        .find(|(_, stack)| carries(stack))
        .map(|(slot, stack)| (AmmunitionSlot::Main(slot), stack.clone()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmmunitionSlot {
    Offhand,
    Main(usize),
}

fn consume_one(inventory: &mut PlayerInventory, slot: AmmunitionSlot) {
    let (storage, index) = match slot {
        AmmunitionSlot::Offhand => (inventory.offhand_mut(), 0),
        AmmunitionSlot::Main(index) => (inventory.main_mut(), index),
    };
    let Some(stack) = storage.get(index).cloned() else { return };
    let remaining = ItemStack {
        count: stack.count.saturating_sub(1),
        ..stack
    };
    storage.set(index, if remaining.is_empty() { ItemStack::air() } else { remaining });
}

pub fn finish_charge(
    mut stages: MessageReader<ItemUseStageMessage>,
    chargers: Res<Chargers>,
    items: Res<ItemRegistry>,
    mut players: Query<(&mut PlayerInventory, &Gamemode), With<Player>>,
    mut finished: MessageWriter<ChargeFinishedMessage>,
    mut changed: MessageWriter<InventoryChangedMessage>,
) {
    for message in stages.read() {
        if message.stage != UseStage::Complete {
            continue;
        }
        let Some(charger) = chargers.0.get(&message.item) else { continue };
        let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) else { continue };
        let slot = message.slot as usize;
        let Some(mut crossbow) = inventory.main().get(slot).cloned().filter(|stack| stack.id == message.item) else {
            continue;
        };
        let creative = *gamemode == Gamemode::Creative;
        let found = find_ammunition(&inventory, charger);
        let ammunition = match (&found, creative) {
            (Some((_, stack)), _) => stack.clone(),
            (None, true) => {
                let Some(id) = charger.ammunition.first() else { continue };
                ItemStack {
                    id: *id,
                    count: 1,
                    ..ItemStack::default()
                }
            }
            (None, false) => {
                charger.unload(&mut crossbow);
                inventory.main_mut().set(slot, crossbow);
                continue;
            }
        };
        let count = charger.loaded_count(&crossbow);
        charger.load(&items, &mut crossbow, &ammunition, count);
        inventory.main_mut().set(slot, crossbow);
        if let (Some((ammunition_slot, _)), false) = (found, creative) {
            consume_one(&mut inventory, ammunition_slot);
        }
        finished.write(ChargeFinishedMessage { entity: message.entity });
        changed.write(InventoryChangedMessage { entity: message.entity });
    }
}

type Firing = (&'static Transform, &'static DimensionId, &'static Gamemode, &'static mut PlayerInventory, Has<Dead>);

#[allow(clippy::too_many_arguments)]
pub fn fire_charged(
    mut uses: MessageReader<ItemUseMessage>,
    chargers: Res<Chargers>,
    items: Res<ItemRegistry>,
    mut shooters: Query<Firing, With<Player>>,
    mut launching: Launching,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut wear: MessageWriter<ItemWearMessage>,
    mut changed: MessageWriter<InventoryChangedMessage>,
) {
    for message in uses.read() {
        if message.kind != ItemUseKind::Start {
            continue;
        }
        let Some(charger) = chargers.0.get(&message.item) else { continue };
        let Ok((transform, dimension, gamemode, mut inventory, dead)) = shooters.get_mut(message.entity) else {
            continue;
        };
        let slot = message.slot as usize;
        if dead || !gamemode.allows_interaction() {
            continue;
        }
        let Some(mut crossbow) = inventory.main().get(slot).cloned().filter(|stack| stack.id == message.item) else {
            continue;
        };
        let Some(loaded) = charger.charged_item(&items, &crossbow) else { continue };
        charger.unload(&mut crossbow);
        inventory.main_mut().set(slot, crossbow);
        let aim = look_direction(transform.rotation);
        for angle in charger.shot_angles(loaded.count) {
            if launching.spawn_rocket(loaded.id, &items, ItemStack { count: 1, ..loaded.clone() }, transform.position, rotated_offset(aim, angle), dimension.0) {
                continue;
            }
            launching.spawn(
                &charger.launcher,
                message.entity,
                transform,
                dimension.0,
                rotated_offset(aim, angle),
                charger.launcher.power,
                ItemStack { count: 1, ..loaded.clone() },
            );
        }
        sounds.write(LevelSoundMessage {
            dimension_id: dimension.0,
            name: charger.fire_sound,
            position: transform.position,
            data: NO_SOUND_DATA,
        });
        wear.write(ItemWearMessage {
            entity: message.entity,
            target: WearTarget::Main(slot),
            amount: charger.wear(loaded.count),
        });
        changed.write(InventoryChangedMessage { entity: message.entity });
    }
}

pub struct CrossbowPlugin;

impl Plugin for CrossbowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Chargers>()
            .init_resource::<AiRng>()
            .add_message::<ChargeFinishedMessage>()
            .add_message::<ItemWearMessage>()
            .add_systems(
                Tick,
                (
                    finish_charge.after(start_item_use).in_set(crate::schedule::GameSet::Actors),
                    fire_charged
                        .after(start_item_use)
                        .before(crate::actor::projectile::tick_projectiles)
                        .in_set(crate::actor::viewers::ActorSet::Simulate),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::enchantment;

    fn charger() -> Charger {
        Charger {
            charged_key: "chargedItem",
            ammunition: vec![5],
            launcher: Launcher {
                projectile: "minecraft:arrow".into(),
                power: 3.15,
                draw: None,
                ammunition: None,
                cooldown: 0,
                cooldown_category: None,
                pitch_offset: 0.0,
                spawn_offset: [0.0; 3],
                uncertainty: 1.0,
                toggle: None,
                durability: 0,
                melee_wear: 0,
                release_sound: None,
                riptide: None,
            },
            multishot: Some(Multishot {
                enchantment: enchantment::MULTISHOT,
                count: 3,
                spread_degrees: 10.0,
            }),
            fire_sound: "crossbow.shoot",
            single_wear: 1,
            multishot_wear: 3,
        }
    }

    #[test]
    fn multishot_loads_three_and_fires_at_minus_ten_zero_and_plus_ten_degrees() {
        let charger = charger();
        let mut crossbow = ItemStack {
            id: 9,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(charger.loaded_count(&crossbow), 1);
        assert_eq!(charger.shot_angles(1), vec![0.0]);
        crossbow.edit_data(|data| data.enchant(enchantment::MULTISHOT, 1));
        assert_eq!(charger.loaded_count(&crossbow), 3);
        assert_eq!(charger.shot_angles(3), vec![-10.0, 0.0, 10.0]);
        assert!(charger.shot_angles(0).is_empty());
    }

    #[test]
    fn durability_is_three_for_multishot_and_one_for_a_single_arrow() {
        let charger = charger();
        assert_eq!(charger.wear(1), 1);
        assert_eq!(charger.wear(3), 3);
    }

    #[test]
    fn the_charge_is_kept_in_user_data_under_the_charged_item_key_and_clears() {
        let charger = charger();
        let mut world = bevy_ecs::world::World::new();
        use bevy_ecs::system::RunSystemOnce;
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let arrow = items.get("minecraft:arrow").expect("arrow exists");
        let charger = Charger { ammunition: vec![arrow], ..charger };
        let mut crossbow = ItemStack {
            id: 9,
            count: 1,
            ..ItemStack::default()
        };
        assert!(!charger.is_charged(&crossbow));
        charger.load(
            &items,
            &mut crossbow,
            &ItemStack {
                id: arrow,
                count: 4,
                ..ItemStack::default()
            },
            3,
        );
        assert!(charger.is_charged(&crossbow));
        let loaded = charger.charged_item(&items, &crossbow).expect("loaded");
        assert_eq!((loaded.id, loaded.count), (arrow, 3));
        charger.unload(&mut crossbow);
        assert!(!charger.is_charged(&crossbow));
        assert_eq!(crossbow.data, None);
    }

    #[test]
    fn a_loaded_rocket_keeps_its_firework_tag() {
        let charger = charger();
        let mut world = bevy_ecs::world::World::new();
        use bevy_ecs::system::RunSystemOnce;
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let rocket = items.get("minecraft:firework_rocket").expect("rocket exists");
        let mut fireworks = nbtx::Compound::new();
        fireworks.insert("Flight".into(), nbtx::Value::Byte(2));
        let mut extra = nbtx::Compound::new();
        extra.insert("Fireworks".into(), nbtx::Value::Compound(fireworks));
        let mut ammunition = ItemStack {
            id: rocket,
            count: 1,
            ..ItemStack::default()
        };
        ammunition.edit_data(|data| data.extra = Some(nbtx::Value::Compound(extra.clone())));
        let mut crossbow = ItemStack {
            id: 9,
            count: 1,
            ..ItemStack::default()
        };
        charger.load(&items, &mut crossbow, &ammunition, 1);
        let loaded = charger.charged_item(&items, &crossbow).expect("loaded");
        assert_eq!(loaded.data.and_then(|data| data.extra), Some(nbtx::Value::Compound(extra)));
    }
}
