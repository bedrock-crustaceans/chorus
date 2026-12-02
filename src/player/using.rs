use crate::Tick;
use crate::item::item_stack::ItemStack;
use crate::player::gamemode::Gamemode;
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum UseRequirement {
    Always,
    Ammo(Vec<i16>),
    UnchargedWithAmmo { ammo: Vec<i16>, charge_key: &'static str },
    Undamaged,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseDuration {
    UntilReleased,
    Ticks(u32),
    Enchanted { base: u32, per_level: u32, enchantment: u16 },
}

impl UseDuration {
    fn ticks(self, stack: &ItemStack) -> Option<u32> {
        match self {
            Self::UntilReleased => None,
            Self::Ticks(ticks) => Some(ticks),
            Self::Enchanted { base, per_level, enchantment } => Some(base.saturating_sub(per_level * u32::from(stack.enchantment_level(enchantment)))),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UseRule {
    pub requirement: UseRequirement,
    pub duration: UseDuration,
}

#[derive(Resource, Default, Debug)]
pub struct ItemUseRules(pub HashMap<i16, UseRule>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveUse {
    pub item: i16,
    pub slot: u8,
    pub remaining: Option<u32>,
    pub since: i64,
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemInUse(pub Option<ActiveUse>);

impl ItemInUse {
    pub fn held_ticks(&self, item: i16, slot: u8, now: i64) -> Option<u32> {
        self.0
            .filter(|active| active.item == item && active.slot == slot)
            .map(|active| u32::try_from(now - active.since).unwrap_or(0))
    }
}

impl UseRule {
    fn allows(&self, stack: &ItemStack, inventory: &PlayerInventory, items: &ItemRegistry, creative: bool) -> bool {
        let has_ammo = |ammo: &[i16]| {
            creative
                || inventory
                    .offhand()
                    .slots()
                    .iter()
                    .chain(inventory.main().slots())
                    .any(|candidate| !candidate.is_empty() && ammo.contains(&candidate.id))
        };
        match &self.requirement {
            UseRequirement::Always => true,
            UseRequirement::Ammo(ammo) => has_ammo(ammo),
            UseRequirement::UnchargedWithAmmo { ammo, charge_key } => !charged(stack, charge_key) && has_ammo(ammo),
            UseRequirement::Undamaged => items.max_durability(stack.id).is_none_or(|max| stack.data.as_ref().map_or(0, |data| data.damage) < max),
        }
    }
}

fn charged(stack: &ItemStack, key: &str) -> bool {
    let Some(nbtx::Value::Compound(extra)) = stack.data.as_ref().and_then(|data| data.extra.as_ref()) else {
        return false;
    };
    extra.get(key.as_bytes()).is_some()
}

type Using = (&'static mut ItemInUse, &'static PlayerInventory, &'static Gamemode);

pub fn start_item_use(mut reader: MessageReader<ItemUseMessage>, rules: Res<ItemUseRules>, items: Res<ItemRegistry>, server: Res<ServerState>, mut players: Query<Using>) {
    let now = server.tick();
    for message in reader.read() {
        let Ok((mut using, inventory, gamemode)) = players.get_mut(message.entity) else {
            continue;
        };
        match message.kind {
            ItemUseKind::Release => {
                if using.0.is_some() {
                    using.0 = None;
                }
            }
            ItemUseKind::Start => {
                let held = inventory.held_item();
                let slot = inventory.held_slot();
                if held.is_empty() || using.0.is_some_and(|active| active.item == held.id && active.slot == slot) {
                    continue;
                }
                let Some(rule) = rules.0.get(&held.id) else { continue };
                if rule.allows(held, inventory, &items, *gamemode == Gamemode::Creative) {
                    using.0 = Some(ActiveUse {
                        item: held.id,
                        slot,
                        remaining: rule.duration.ticks(held),
                        since: now,
                    });
                }
            }
        }
    }
}

pub fn tick_item_use(mut players: Query<(&mut ItemInUse, &PlayerInventory)>) {
    for (mut using, inventory) in &mut players {
        let Some(active) = using.0 else { continue };
        let held = inventory.held_item();
        if held.is_empty() || held.id != active.item || inventory.held_slot() != active.slot {
            using.0 = None;
            continue;
        }
        match active.remaining.map(|ticks| ticks.saturating_sub(1)) {
            Some(0) => using.0 = None,
            remaining @ Some(_) => using.0 = Some(ActiveUse { remaining, ..active }),
            None => {}
        }
    }
}

pub struct ItemUsePlugin;

impl Plugin for ItemUsePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ItemUseRules>()
            .add_message::<ItemUseMessage>()
            .add_systems(Tick, (tick_item_use, start_item_use).chain().in_set(crate::schedule::GameSet::Actors));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::enchantment;

    fn stack(id: i16) -> ItemStack {
        ItemStack { id, count: 1, ..ItemStack::default() }
    }

    #[test]
    fn enchanted_durations_shorten_per_level_and_never_underflow() {
        let duration = UseDuration::Enchanted {
            base: 25,
            per_level: 5,
            enchantment: enchantment::QUICK_CHARGE,
        };
        let mut quick = stack(1);
        assert_eq!(duration.ticks(&quick), Some(25));
        quick.data = Some(Box::new(crate::item::item_data::ItemData {
            enchantments: vec![(enchantment::QUICK_CHARGE, 3)],
            ..Default::default()
        }));
        assert_eq!(duration.ticks(&quick), Some(10));
        quick.data.as_mut().unwrap().enchantments = vec![(enchantment::QUICK_CHARGE, 9)];
        assert_eq!(duration.ticks(&quick), Some(0));
        assert_eq!(UseDuration::UntilReleased.ticks(&quick), None);
    }

    #[test]
    fn use_ends_when_the_held_item_or_slot_changes_or_the_time_runs_out() {
        let mut world = World::new();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, stack(7));
        let player = world
            .spawn((
                inventory,
                ItemInUse(Some(ActiveUse {
                    item: 7,
                    slot: 0,
                    remaining: Some(2),
                    since: 0,
                })),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(tick_item_use);
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0.and_then(|active| active.remaining), Some(1));
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0, None);

        world.get_mut::<ItemInUse>(player).unwrap().0 = Some(ActiveUse {
            item: 7,
            slot: 0,
            remaining: None,
            since: 0,
        });
        world.get_mut::<PlayerInventory>(player).unwrap().set_held_slot(1);
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0, None);
    }

    #[test]
    fn a_release_reports_how_long_the_same_item_was_held() {
        let using = ItemInUse(Some(ActiveUse {
            item: 5,
            slot: 2,
            remaining: None,
            since: 100,
        }));
        assert_eq!(using.held_ticks(5, 2, 132), Some(32));
        assert_eq!(using.held_ticks(5, 3, 132), None);
        assert_eq!(using.held_ticks(6, 2, 132), None);
        assert_eq!(ItemInUse::default().held_ticks(5, 2, 132), None);
    }

    #[test]
    fn a_clock_that_went_backwards_is_not_a_negative_hold() {
        let using = ItemInUse(Some(ActiveUse {
            item: 1,
            slot: 0,
            remaining: None,
            since: 100,
        }));
        assert_eq!(using.held_ticks(1, 0, 90), Some(0));
    }
}
