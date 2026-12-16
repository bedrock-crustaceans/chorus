pub mod sync;

use crate::block_edit::BlockBroken;
use crate::level::{DimensionId, LevelStates};
use crate::network::handler::play::PlayerInputReceived;
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, DamageStage, Dead, Health, HealthChanged};
use crate::player::movement::locomotion::Locomotion;
use crate::player::persistence::JoinData;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Add, Commands, Entity, Has, On, Query, RemovedComponents, ResMut, With, Without};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};

pub use chorus_game::player::hunger::*;

/// Exhaustion and starvation, after hunger is reset on respawn.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HungerSystems;

pub struct HungerPlugin;

impl Plugin for HungerPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, Hunger>();
        app.add_observer(restore_on_join)
            .add_systems(
                crate::schedule::Actors,
                ((reset_on_respawn, (exert_from_activity, tick_hunger).in_set(HungerSystems)).chain().in_set(DamageStage::Request),),
            )
            .add_systems(crate::schedule::Actors, sync::sync_hunger.in_set(DamageStage::Done));
    }
}

fn restore_on_join(trigger: On<Add<Player>>, joined: Query<&JoinData>, mut commands: Commands) {
    if let Ok(data) = joined.get(trigger.entity) {
        commands.entity(trigger.entity).insert(Hunger::from_join(data));
    }
}

pub fn reset_on_respawn(mut revived: RemovedComponents<Dead>, mut players: Query<&mut Hunger>) {
    for entity in revived.read() {
        if let Ok(mut hunger) = players.get_mut(entity) {
            hunger.reset();
        }
    }
}

pub fn exert_from_activity(
    mut inputs: MessageReader<PlayerInputReceived>,
    mut breaks: MessageReader<BlockBroken>,
    mut players: Query<(&mut Hunger, &Gamemode, &mut Locomotion, Has<Dead>), With<Player>>,
) {
    for (mut hunger, gamemode, mut locomotion, dead) in &mut players {
        let travelled = locomotion.take_travelled();
        if !dead {
            hunger.travel(travelled, *gamemode);
        }
    }

    for input in inputs.read() {
        let Ok((mut hunger, gamemode, _, false)) = players.get_mut(input.entity) else {
            continue;
        };
        if let Some(sprinting) = input.sprinting {
            hunger.set_sprinting(sprinting);
        }
        if input.jumped {
            hunger.jump(*gamemode);
        }
    }

    for broken in breaks.read() {
        if let Ok((mut hunger, gamemode, _, false)) = players.get_mut(broken.entity) {
            hunger.exert(BREAK_EXHAUSTION, *gamemode);
        }
    }
}

type Feeding = (Entity, &'static mut Hunger, &'static mut Health, &'static Gamemode, &'static DimensionId);

pub fn tick_hunger(
    states: LevelStates,
    mut players: Query<Feeding, (With<Player>, Without<Dead>)>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut healed: MessageWriter<HealthChanged>,
    mut commands: Commands,
) {
    for (entity, mut hunger, mut health, gamemode, dimension) in &mut players {
        let rules = HungerRules::of(states.state_or_default(*dimension));
        let before = hunger.levels();
        let effect = hunger.tick(health.current(), health.max(), *gamemode, rules);
        hunger.review_change(entity, before, &mut commands);
        match effect {
            HungerEffect::Nothing => {}
            HungerEffect::Heal => {
                if health.heal(HEAL_AMOUNT) {
                    healed.write(HealthChanged { entity });
                }
            }
            HungerEffect::Starve => {
                requests.write(DamageRequest::new(ids.allocate(), entity, STARVE_DAMAGE, DamageSource::Starvation));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::world_state::Difficulty;

    fn with_food(food: f32) -> Hunger {
        let mut hunger = Hunger::default();
        hunger.food = food;
        hunger
    }

    fn run(hunger: &mut Hunger, ticks: u32, health: f32) -> Vec<(u32, HungerEffect)> {
        run_with(hunger, ticks, health, HungerRules::default())
    }

    fn run_with(hunger: &mut Hunger, ticks: u32, health: f32, rules: HungerRules) -> Vec<(u32, HungerEffect)> {
        (1..=ticks)
            .map(|tick| (tick, hunger.tick(health, 20.0, Gamemode::Survival, rules)))
            .filter(|(_, effect)| *effect != HungerEffect::Nothing)
            .collect()
    }

    #[test]
    fn exhaustion_below_the_threshold_is_kept() {
        let mut hunger = Hunger::default();
        hunger.exert(3.9, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival, HungerRules::default());
        assert_eq!((hunger.food, hunger.saturation), (20.0, 5.0));
        assert!((hunger.exhaustion - 3.9).abs() < 1e-6);
    }

    #[test]
    fn exhaustion_drains_saturation_then_food() {
        let mut hunger = Hunger::default();
        hunger.exert(4.0, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival, HungerRules::default());
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (20.0, 4.0, 0.0));

        hunger.saturation = 0.0;
        hunger.exert(8.5, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival, HungerRules::default());
        assert_eq!(hunger.food, 18.0);
        assert!((hunger.exhaustion - 0.5).abs() < 1e-6);

        hunger.food = 0.0;
        hunger.exert(4.0, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival, HungerRules::default());
        assert_eq!(hunger.food, 0.0);
    }

    #[test]
    fn eating_only_resyncs_when_food_or_saturation_change() {
        let mut hunger = Hunger::default();
        hunger.take_dirty();
        hunger.eat(1.0, 1.0);
        assert!(hunger.take_dirty());
        hunger.eat(20.0, 20.0);
        hunger.take_dirty();
        hunger.eat(20.0, 20.0);
        assert!(!hunger.take_dirty());
    }

    #[test]
    fn sprinting_and_jumping_cost_exhaustion() {
        let mut hunger = Hunger::default();
        hunger.travel(10.0, Gamemode::Survival);
        assert_eq!(hunger.exhaustion, 0.0);
        hunger.jump(Gamemode::Survival);
        assert!((hunger.exhaustion - JUMP_EXHAUSTION).abs() < 1e-6);

        let mut hunger = Hunger::default();
        hunger.set_sprinting(true);
        hunger.travel(10.0, Gamemode::Survival);
        assert!((hunger.exhaustion - 1.0).abs() < 1e-6);
        hunger.jump(Gamemode::Survival);
        assert!((hunger.exhaustion - 1.2).abs() < 1e-6);
    }

    #[test]
    fn creative_and_spectator_do_not_lose_hunger() {
        for gamemode in [Gamemode::Creative, Gamemode::Spectator] {
            let mut hunger = Hunger::default();
            hunger.set_sprinting(true);
            hunger.travel(100.0, gamemode);
            hunger.jump(gamemode);
            hunger.exert(BREAK_EXHAUSTION, gamemode);
            assert_eq!(hunger.exhaustion, 0.0);

            hunger.food = 0.0;
            for _ in 0..200 {
                assert_eq!(hunger.tick(10.0, 20.0, gamemode, HungerRules::default()), HungerEffect::Nothing);
            }
        }
    }

    #[test]
    fn well_fed_players_heal_every_80_ticks_and_pay_exhaustion() {
        let mut hunger = Hunger::default();
        assert_eq!(run(&mut hunger, 240, 10.0), vec![(80, HungerEffect::Heal), (160, HungerEffect::Heal), (240, HungerEffect::Heal)]);
        assert_eq!(hunger.saturation, 2.0);

        let mut full = Hunger::default();
        assert!(run(&mut full, 200, 20.0).is_empty());

        let mut hungry = with_food(17.0);
        assert!(run(&mut hungry, 200, 10.0).is_empty());
    }

    #[test]
    fn starving_players_take_damage_every_80_ticks_down_to_one_health() {
        let mut hunger = with_food(0.0);
        assert_eq!(run(&mut hunger, 160, 10.0), vec![(80, HungerEffect::Starve), (160, HungerEffect::Starve)]);
        assert!(run(&mut hunger, 200, 1.0).is_empty());
    }

    #[test]
    fn starvation_stops_at_a_floor_set_by_difficulty() {
        let rules = |difficulty| HungerRules { difficulty, ..HungerRules::default() };
        let starves = |difficulty, health| !run_with(&mut with_food(0.0), 80, health, rules(difficulty)).is_empty();
        assert!(starves(Difficulty::Hard, 1.0));
        assert!(!starves(Difficulty::Normal, 1.0));
        assert!(starves(Difficulty::Normal, 2.0));
        assert!(!starves(Difficulty::Easy, 10.0));
        assert!(starves(Difficulty::Easy, 11.0));
    }

    #[test]
    fn natural_regeneration_off_stops_hunger_healing() {
        let rules = HungerRules {
            natural_regeneration: false,
            ..HungerRules::default()
        };
        assert!(run_with(&mut Hunger::default(), 240, 10.0, rules).is_empty());
    }

    #[test]
    fn peaceful_restores_a_food_point_every_ten_ticks() {
        let rules = HungerRules {
            difficulty: Difficulty::Peaceful,
            ..HungerRules::default()
        };
        let mut hunger = with_food(10.0);
        run_with(&mut hunger, 30, 20.0, rules);
        assert_eq!(hunger.food, 13.0);
    }

    #[test]
    fn eating_adds_food_and_saturation_capped_at_food() {
        let mut hunger = with_food(10.0);
        hunger.saturation = 0.0;
        hunger.eat(4.0, 2.5);
        assert_eq!((hunger.food, hunger.saturation), (14.0, 2.5));
        assert!(hunger.take_dirty());

        hunger.eat(8.0, 12.5);
        assert_eq!((hunger.food, hunger.saturation), (20.0, 15.0));

        let mut nearly_full = with_food(19.0);
        nearly_full.saturation = 18.0;
        nearly_full.eat(5.0, 6.0);
        assert_eq!((nearly_full.food, nearly_full.saturation), (20.0, 20.0));
    }

    #[test]
    fn restored_values_are_clamped_and_missing_ones_keep_defaults() {
        let hunger = Hunger::restored(Some(7.0), Some(3.0), Some(1.5));
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (7.0, 3.0, 1.5));
        let mut restored = hunger;
        assert!(restored.take_dirty());

        let hunger = Hunger::restored(Some(2.0), Some(9.0), Some(50.0));
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (2.0, 2.0, EXHAUSTION_THRESHOLD));

        let hunger = Hunger::restored(None, Some(f32::NAN), Some(-1.0));
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (MAX_FOOD, START_SATURATION, 0.0));
    }

    #[test]
    fn reset_restores_the_starting_values() {
        let mut hunger = with_food(3.0);
        hunger.saturation = 0.0;
        hunger.exhaustion = 2.0;
        hunger.set_sprinting(true);
        hunger.reset();
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (20.0, 5.0, 0.0));
        assert!(!hunger.is_sprinting());
        assert!(hunger.take_dirty());
    }
}
