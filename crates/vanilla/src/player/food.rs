use crate::actor::item::spawn_item;
use crate::entity::components::transform::Transform;
use crate::inventory::{InventoryChanged, PlayerInventory};
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::{FoodEffect, ItemFood};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::player::Player;
use crate::player::effect::{ActiveEffect, EffectKind, Effects, seconds_to_ticks};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageStage, Dead};
use crate::player::hunger::{Hunger, HungerSystems, MAX_FOOD, drains_hunger};
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;

pub use chorus_game::player::food::*;

pub fn can_eat(gamemode: Gamemode, hunger: &Hunger, food: &ItemFood) -> bool {
    drains_hunger(gamemode) && (food.always_edible || hunger.food < MAX_FOOD)
}

fn effect_kind(effect: &FoodEffect) -> Option<EffectKind> {
    EffectKind::from_name(&effect.name).or_else(|| effect.id.and_then(EffectKind::from_id))
}

fn apply_food_effects(effects: &mut Effects, food: &ItemFood, roll: &mut impl FnMut() -> f32) {
    for effect in &food.effects {
        let Some(kind) = effect_kind(effect) else { continue };
        if roll() >= effect.chance {
            continue;
        }
        let remaining = if kind.is_instant() { 1 } else { seconds_to_ticks(effect.duration_seconds as i32) };
        effects.apply(kind, ActiveEffect::new(effect.amplifier, remaining));
    }
}

pub struct FoodPlugin;

impl Plugin for FoodPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, Eater>();
        app.add_systems(
            crate::schedule::Actors,
            (start_eating, tick_eating.after(HungerSystems)).chain().in_set(DamageStage::Request),
        );
    }
}

type Starting = (&'static mut Eater, &'static PlayerInventory, &'static Hunger, &'static Gamemode, Has<Dead>);

pub fn start_eating(mut reader: MessageReader<ItemUsed>, items: Res<ItemRegistry>, mut players: Query<Starting>) {
    for message in reader.read() {
        let Ok((mut eater, inventory, hunger, gamemode, dead)) = players.get_mut(message.entity) else {
            continue;
        };

        match message.kind {
            ItemUseKind::Release => eater.0 = None,
            ItemUseKind::Start => {
                let held = inventory.held_item();
                let edible = !held.is_empty() && items.food(held.id).is_some_and(|food| can_eat(*gamemode, hunger, &food));
                if eater.0.is_none() && !dead && edible {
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
    &'static mut Effects,
    &'static Gamemode,
    &'static Transform,
    &'static DimensionId,
    Has<Dead>,
);

pub fn tick_eating(
    items: Res<ItemRegistry>,
    mut players: Query<(Entity, Chewing), With<Player>>,
    mut changed: MessageWriter<InventoryChanged>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for (entity, (mut eater, mut inventory, mut hunger, mut effects, gamemode, transform, dimension, dead)) in &mut players {
        let Some(mut eating) = eater.0 else { continue };

        let slot = inventory.held_slot();
        let held = inventory.held_item().clone();
        let food = (!held.is_empty()).then(|| items.food(held.id)).flatten();
        let Some(food) = food.filter(|food| !dead && eating.is_holding(slot, held.id) && can_eat(*gamemode, &hunger, food)) else {
            eater.0 = None;
            continue;
        };

        if !eating.tick() {
            eater.0 = Some(eating);
            continue;
        }
        eater.0 = None;

        let before = hunger.levels();
        hunger.eat(food.nutrition, food.saturation);
        hunger.review_change(entity, before, &mut commands);
        apply_food_effects(&mut effects, &food, &mut rand::random::<f32>);

        let remaining = ItemStack { count: held.count - 1, ..held };
        let container = food.converts_to.map(|id| ItemStack { id, count: 1, ..ItemStack::default() });
        match container {
            Some(container) if remaining.is_empty() => {
                inventory.main_mut().set(slot as usize, container);
            }
            container => {
                inventory.main_mut().set(slot as usize, if remaining.is_empty() { ItemStack::air() } else { remaining });
                if let Some(container) = container
                    && !inventory.main_mut().add(container.clone(), items.max_stack_size(container.id))
                {
                    spawn_item(&mut commands, &mut server_state, ItemEntity::new(container), transform.position + Vec3::new(0.0, 0.3, 0.0), *dimension);
                }
            }
        }
        changed.write(InventoryChanged { entity });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    fn registry() -> ItemRegistry {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.remove_resource::<ItemRegistry>().unwrap()
    }

    fn food(items: &ItemRegistry, name: &str) -> Option<ItemFood> {
        items.get(name).and_then(|id| items.food(id))
    }

    #[test]
    fn foods_come_from_the_item_components() {
        let items = registry();
        let beef = food(&items, "minecraft:cooked_beef").unwrap();
        assert!((beef.nutrition - 8.0).abs() < 1e-3 && (beef.saturation - 12.8).abs() < 1e-3);
        let bread = food(&items, "minecraft:bread").unwrap();
        assert!((bread.nutrition - 5.0).abs() < 1e-3 && (bread.saturation - 6.0).abs() < 1e-3);
        assert_eq!(food(&items, "minecraft:stone"), None);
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
        let items = registry();
        let bread = food(&items, "minecraft:bread").unwrap();
        let golden_apple = food(&items, "minecraft:golden_apple").unwrap();
        let hungry = Hunger::restored(Some(19.0), None, None);
        let full = Hunger::default();
        assert!(can_eat(Gamemode::Survival, &hungry, &bread));
        assert!(can_eat(Gamemode::Adventure, &hungry, &bread));
        assert!(!can_eat(Gamemode::Creative, &hungry, &bread));
        assert!(!can_eat(Gamemode::Spectator, &hungry, &bread));
        assert!(!can_eat(Gamemode::Survival, &full, &bread));
        assert!(can_eat(Gamemode::Survival, &full, &golden_apple));
    }

    #[test]
    fn stews_and_bottled_food_leave_their_container() {
        let items = registry();
        let bowl = items.get("minecraft:bowl");
        assert!(bowl.is_some());
        assert_eq!(food(&items, "minecraft:mushroom_stew").unwrap().converts_to, bowl);
        assert_eq!(food(&items, "minecraft:honey_bottle").unwrap().converts_to, items.get("minecraft:glass_bottle"));
        assert_eq!(food(&items, "minecraft:bread").unwrap().converts_to, None);
    }

    #[test]
    fn golden_apples_grant_their_effects() {
        let items = registry();
        let golden_apple = food(&items, "minecraft:golden_apple").unwrap();
        let mut effects = Effects::default();
        apply_food_effects(&mut effects, &golden_apple, &mut || 0.0);
        assert_eq!(effects.get(EffectKind::Regeneration).map(|effect| effect.amplifier), Some(1));
        assert_eq!(effects.get(EffectKind::Absorption).map(|effect| effect.amplifier), Some(0));
        assert_eq!(effects.get(EffectKind::Absorption).map(|effect| effect.remaining), Some(seconds_to_ticks(120)));
    }

    #[test]
    fn food_effects_respect_their_chance() {
        let items = registry();
        let rotten_flesh = food(&items, "minecraft:rotten_flesh").unwrap();
        let mut effects = Effects::default();
        apply_food_effects(&mut effects, &rotten_flesh, &mut || 0.9);
        assert!(effects.get(EffectKind::Hunger).is_none());
        apply_food_effects(&mut effects, &rotten_flesh, &mut || 0.1);
        assert!(effects.get(EffectKind::Hunger).is_some());
    }

    fn eat_once(cancel: bool) -> Hunger {
        use crate::player::health::Health;
        use bevy_ecs::prelude::On;

        let items = registry();
        let bread = items.get("minecraft:bread").unwrap();
        let mut world = World::new();
        world.insert_resource(items);
        world.insert_resource(ServerState::new());
        world.init_resource::<bevy_ecs::message::Messages<InventoryChanged>>();
        if cancel {
            world.add_observer(|mut attempt: On<crate::player::hunger::HungerChangeAttempt>| attempt.cancel());
        }
        let mut inventory = PlayerInventory::default();
        inventory.main_mut().set(0, ItemStack { id: bread, count: 1, ..ItemStack::default() });
        let mut hunger = Hunger::restored(Some(10.0), Some(0.0), None);
        hunger.take_dirty();
        let mut eating = Eating::start(0, bread);
        for _ in 1..EAT_TICKS {
            eating.tick();
        }
        let player = world
            .spawn((
                Player,
                Eater(Some(eating)),
                inventory,
                hunger,
                Effects::default(),
                Gamemode::Survival,
                Transform::default(),
                DimensionId::default(),
                Health::default(),
            ))
            .id();
        world.run_system_once(tick_eating).unwrap();
        *world.get::<Hunger>(player).unwrap()
    }

    #[test]
    fn eating_adds_food_when_nothing_objects() {
        assert!(eat_once(false).food > 10.0);
    }

    #[test]
    fn cancelling_the_hunger_change_stops_the_food_gain() {
        let hunger = eat_once(true);
        assert_eq!((hunger.food, hunger.saturation), (10.0, 0.0));
    }
}
