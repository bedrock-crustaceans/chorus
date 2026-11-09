use crate::Tick;
use crate::item::item_stack::ItemStack;
use crate::network::handler::inventory::resync;
use crate::network::handler::item_use::{ItemUseKind, ItemUseMessage};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageSet, Dead};
use crate::player::hunger::{Hunger, MAX_FOOD, drains_hunger};
use crate::player::inventory::PlayerInventory;
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Component, Has, Query, Res, With};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub const EAT_TICKS: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Food {
    pub nutrition: f32,
    pub saturation: f32,
}

const FOODS: &[(&str, f32, f32)] = &[
    ("minecraft:apple", 4.0, 2.4),
    ("minecraft:baked_potato", 5.0, 6.0),
    ("minecraft:beef", 3.0, 1.8),
    ("minecraft:beetroot", 1.0, 1.2),
    ("minecraft:bread", 5.0, 6.0),
    ("minecraft:carrot", 3.0, 3.6),
    ("minecraft:cooked_beef", 8.0, 12.8),
    ("minecraft:cooked_chicken", 6.0, 7.2),
    ("minecraft:cooked_cod", 5.0, 6.0),
    ("minecraft:cooked_mutton", 6.0, 9.6),
    ("minecraft:cooked_porkchop", 8.0, 12.8),
    ("minecraft:cooked_rabbit", 5.0, 6.0),
    ("minecraft:cooked_salmon", 6.0, 9.6),
    ("minecraft:cookie", 2.0, 0.4),
    ("minecraft:golden_carrot", 6.0, 14.4),
    ("minecraft:melon_slice", 2.0, 1.2),
    ("minecraft:mushroom_stew", 6.0, 7.2),
    ("minecraft:mutton", 2.0, 1.2),
    ("minecraft:porkchop", 3.0, 1.8),
    ("minecraft:potato", 1.0, 0.6),
    ("minecraft:pumpkin_pie", 8.0, 4.8),
    ("minecraft:sweet_berries", 2.0, 0.4),
];

pub fn food_of(identifier: &str) -> Option<Food> {
    FOODS.iter().find(|(name, _, _)| *name == identifier).map(|&(_, nutrition, saturation)| Food { nutrition, saturation })
}

pub fn can_eat(gamemode: Gamemode, hunger: &Hunger) -> bool {
    drains_hunger(gamemode) && hunger.food < MAX_FOOD
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eating {
    slot: u8,
    item: i16,
    remaining: u32,
}

impl Eating {
    pub fn start(slot: u8, item: i16) -> Self {
        Self { slot, item, remaining: EAT_TICKS }
    }

    pub fn is_holding(&self, slot: u8, item: i16) -> bool {
        self.slot == slot && self.item == item
    }

    pub fn tick(&mut self) -> bool {
        self.remaining = self.remaining.saturating_sub(1);
        self.remaining == 0
    }
}

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Eater(pub Option<Eating>);

pub struct FoodPlugin;

impl Plugin for FoodPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ItemUseMessage>().add_systems(Tick, (start_eating, tick_eating).chain().in_set(DamageSet::Request));
    }
}

type Starting = (&'static mut Eater, &'static PlayerInventory, &'static Hunger, &'static Gamemode, Has<Dead>);

pub fn start_eating(mut reader: MessageReader<ItemUseMessage>, items: Res<ItemRegistry>, mut players: Query<Starting>) {
    for message in reader.read() {
        let Ok((mut eater, inventory, hunger, gamemode, dead)) = players.get_mut(message.entity) else {
            continue;
        };

        match message.kind {
            ItemUseKind::Release => eater.0 = None,
            ItemUseKind::Start => {
                let held = inventory.held_item();
                let edible = !held.is_empty() && items.identifier(held.id).and_then(food_of).is_some();
                if eater.0.is_none() && !dead && edible && can_eat(*gamemode, hunger) {
                    eater.0 = Some(Eating::start(inventory.held_slot(), held.id));
                }
            }
        }
    }
}

type Chewing = (
    &'static mut Eater,
    &'static mut PlayerInventory,
    &'static mut Hunger,
    &'static Gamemode,
    &'static mut Session,
    Has<Dead>,
);

pub fn tick_eating(items: Res<ItemRegistry>, mut players: Query<Chewing, With<Player>>) {
    for (mut eater, mut inventory, mut hunger, gamemode, mut session, dead) in &mut players {
        let Some(mut eating) = eater.0 else { continue };

        let slot = inventory.held_slot();
        let held = inventory.held_item().clone();
        if dead || held.is_empty() || !eating.is_holding(slot, held.id) || !can_eat(*gamemode, &hunger) {
            eater.0 = None;
            continue;
        }

        if !eating.tick() {
            eater.0 = Some(eating);
            continue;
        }
        eater.0 = None;

        let Some(food) = items.identifier(held.id).and_then(food_of) else { continue };
        hunger.eat(food.nutrition, food.saturation);

        let remaining = ItemStack { count: held.count - 1, ..held };
        inventory.main_mut().set(slot as usize, if remaining.is_empty() { ItemStack::air() } else { remaining });
        if session.get_state() == SessionState::Play {
            resync(&mut session, &inventory);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    #[test]
    fn known_foods_resolve_and_others_do_not() {
        assert_eq!(food_of("minecraft:cooked_beef"), Some(Food { nutrition: 8.0, saturation: 12.8 }));
        assert_eq!(food_of("minecraft:bread"), Some(Food { nutrition: 5.0, saturation: 6.0 }));
        assert_eq!(food_of("minecraft:stone"), None);
        assert_eq!(food_of("bread"), None);
    }

    #[test]
    fn every_listed_food_is_a_registered_item() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        let items = world.resource::<ItemRegistry>();
        for (name, nutrition, saturation) in FOODS {
            assert!(items.get(name).is_some(), "{name} is not an item");
            assert!(*nutrition > 0.0 && *saturation > 0.0);
        }
    }

    #[test]
    fn eating_finishes_after_exactly_the_eat_duration() {
        let mut eating = Eating::start(2, 300);
        for _ in 1..EAT_TICKS {
            assert!(!eating.tick());
        }
        assert!(eating.tick());
    }

    #[test]
    fn eating_only_continues_with_the_same_item_in_the_same_slot() {
        let eating = Eating::start(2, 300);
        assert!(eating.is_holding(2, 300));
        assert!(!eating.is_holding(3, 300));
        assert!(!eating.is_holding(2, 301));
    }

    #[test]
    fn only_hungry_survival_and_adventure_players_can_eat() {
        let hungry = Hunger::restored(Some(19.0), None, None);
        let full = Hunger::default();
        assert!(can_eat(Gamemode::Survival, &hungry));
        assert!(can_eat(Gamemode::Adventure, &hungry));
        assert!(!can_eat(Gamemode::Creative, &hungry));
        assert!(!can_eat(Gamemode::Spectator, &hungry));
        assert!(!can_eat(Gamemode::Survival, &full));
    }
}
