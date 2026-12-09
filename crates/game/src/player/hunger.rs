use crate::level::world_state::{Difficulty, WorldState};
use crate::player::gamemode::Gamemode;
use crate::player::persistence::JoinData;
use bevy_ecs::prelude::{Commands, Component, Entity, EntityEvent, World};
use bevy_ecs::system::Command;

pub const MAX_FOOD: f32 = 20.0;

pub const START_SATURATION: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HungerRules {
    pub difficulty: Difficulty,
    pub natural_regeneration: bool,
}

impl Default for HungerRules {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Normal,
            natural_regeneration: true,
        }
    }
}

impl HungerRules {
    pub fn of(world: &WorldState) -> Self {
        Self {
            difficulty: world.difficulty,
            natural_regeneration: world.rules.natural_regeneration,
        }
    }

    fn starves(&self, health: f32) -> bool {
        match self.difficulty {
            Difficulty::Hard => true,
            Difficulty::Normal => health > 1.0,
            Difficulty::Easy | Difficulty::Peaceful => health > 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HungerEffect {
    Nothing,
    Heal,
    Starve,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Hunger {
    pub food: f32,
    pub saturation: f32,
    pub exhaustion: f32,
    sprinting: bool,
    timer: u32,
    age: u32,
    dirty: bool,
}

impl Default for Hunger {
    fn default() -> Self {
        Self {
            food: MAX_FOOD,
            saturation: START_SATURATION,
            exhaustion: 0.0,
            sprinting: false,
            timer: 0,
            age: 0,
            dirty: false,
        }
    }
}

impl Hunger {
    pub fn reset(&mut self) {
        *self = Self { dirty: true, ..Self::default() };
    }

    pub fn from_join(data: &JoinData) -> Self {
        data.0
            .as_ref()
            .map_or_else(Self::default, |data| Self::restored(data.vitals.food, data.vitals.saturation, data.vitals.exhaustion))
    }

    pub fn restored(food: Option<f32>, saturation: Option<f32>, exhaustion: Option<f32>) -> Self {
        let defaults = Self::default();
        let valid = |value: Option<f32>, default: f32, max: f32| value.filter(|value| value.is_finite()).map_or(default, |value| value.clamp(0.0, max));
        let food = valid(food, defaults.food, MAX_FOOD);
        Self {
            food,
            saturation: valid(saturation, defaults.saturation, MAX_FOOD).min(food),
            exhaustion: valid(exhaustion, defaults.exhaustion, EXHAUSTION_THRESHOLD),
            dirty: true,
            ..defaults
        }
    }

    pub fn eat(&mut self, nutrition: f32, saturation: f32) {
        let before = (self.food, self.saturation);
        self.food = (self.food + nutrition).min(MAX_FOOD);
        self.saturation = (self.saturation + saturation).min(self.food);
        self.dirty |= (self.food, self.saturation) != before;
    }

    pub fn levels(&self) -> (f32, f32) {
        (self.food, self.saturation)
    }

    pub fn review_change(&self, entity: Entity, before: (f32, f32), commands: &mut Commands) {
        let after = self.levels();
        if after != before {
            commands.queue(review_command(entity, before, after));
        }
    }

    pub fn is_sprinting(&self) -> bool {
        self.sprinting
    }

    pub fn set_sprinting(&mut self, sprinting: bool) {
        self.sprinting = sprinting;
    }

    pub fn exert(&mut self, amount: f32, gamemode: Gamemode) {
        if drains_hunger(gamemode) && amount.is_finite() && amount > 0.0 {
            self.exhaustion += amount;
        }
    }

    pub fn jump(&mut self, gamemode: Gamemode) {
        self.exert(if self.sprinting { SPRINT_JUMP_EXHAUSTION } else { JUMP_EXHAUSTION }, gamemode);
    }

    pub fn travel(&mut self, metres: f32, gamemode: Gamemode) {
        if self.sprinting {
            self.exert(metres * SPRINT_EXHAUSTION_PER_METRE, gamemode);
        }
    }

    pub fn tick(&mut self, health: f32, max_health: f32, gamemode: Gamemode, rules: HungerRules) -> HungerEffect {
        if !drains_hunger(gamemode) {
            self.timer = 0;
            return HungerEffect::Nothing;
        }

        while self.exhaustion >= EXHAUSTION_THRESHOLD {
            self.exhaustion -= EXHAUSTION_THRESHOLD;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1.0).max(0.0);
            }
            self.dirty = true;
        }

        self.age = self.age.wrapping_add(1);
        if rules.difficulty == Difficulty::Peaceful && self.age.is_multiple_of(PEACEFUL_FOOD_INTERVAL_TICKS) && self.food < MAX_FOOD {
            self.food = (self.food + 1.0).min(MAX_FOOD);
            self.dirty = true;
        }

        if rules.natural_regeneration && self.food >= HEAL_MIN_FOOD && health < max_health {
            self.timer += 1;
            if self.timer >= HEAL_INTERVAL_TICKS {
                self.timer = 0;
                self.exhaustion += HEAL_EXHAUSTION;
                return HungerEffect::Heal;
            }
        } else if self.food <= 0.0 {
            self.timer += 1;
            if self.timer >= STARVE_INTERVAL_TICKS {
                self.timer = 0;
                if rules.starves(health) {
                    return HungerEffect::Starve;
                }
            }
        } else {
            self.timer = 0;
        }
        HungerEffect::Nothing
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct HungerChangeAttempt {
    #[event_target]
    pub entity: Entity,
    pub old_food: f32,
    pub old_saturation: f32,
    pub new_food: f32,
    pub new_saturation: f32,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(HungerChangeAttempt);

impl HungerChangeAttempt {
    pub fn new(entity: Entity, before: (f32, f32), after: (f32, f32)) -> Self {
        Self {
            entity,
            old_food: before.0,
            old_saturation: before.1,
            new_food: after.0,
            new_saturation: after.1,
            cancelled: None,
        }
    }
}

fn review_command(entity: Entity, before: (f32, f32), after: (f32, f32)) -> impl Command {
    move |world: &mut World| {
        let mut attempt = HungerChangeAttempt::new(entity, before, after);
        world.trigger_ref(&mut attempt);
        if attempt.is_cancelled()
            && let Some(mut hunger) = world.get_mut::<Hunger>(entity)
        {
            hunger.food = before.0;
            hunger.saturation = before.1;
            hunger.dirty = true;
        }
    }
}

pub const EXHAUSTION_THRESHOLD: f32 = 4.0;

pub const HEAL_MIN_FOOD: f32 = 18.0;

pub const HEAL_INTERVAL_TICKS: u32 = 80;

pub const HEAL_AMOUNT: f32 = 1.0;

pub const HEAL_EXHAUSTION: f32 = 6.0;

pub const STARVE_INTERVAL_TICKS: u32 = 80;

pub const STARVE_DAMAGE: f32 = 1.0;

pub const PEACEFUL_FOOD_INTERVAL_TICKS: u32 = 10;

pub const SPRINT_EXHAUSTION_PER_METRE: f32 = 0.1;

pub const JUMP_EXHAUSTION: f32 = 0.05;

pub const SPRINT_JUMP_EXHAUSTION: f32 = 0.2;

pub const BREAK_EXHAUSTION: f32 = 0.005;

pub fn drains_hunger(gamemode: Gamemode) -> bool {
    matches!(gamemode, Gamemode::Survival | Gamemode::Adventure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::{On, Query};
    use bevy_ecs::system::RunSystemOnce;

    fn drained(world: &mut World, entity: Entity) {
        world
            .run_system_once(move |mut players: Query<&mut Hunger>, mut commands: Commands| {
                let mut hunger = players.get_mut(entity).unwrap();
                let before = hunger.levels();
                hunger.exert(4.0, Gamemode::Survival);
                hunger.tick(20.0, 20.0, Gamemode::Survival, HungerRules::default());
                hunger.review_change(entity, before, &mut commands);
            })
            .unwrap();
    }

    #[test]
    fn hunger_drain_is_unchanged_without_observers() {
        let mut world = World::new();
        let entity = world.spawn(Hunger::default()).id();
        drained(&mut world, entity);
        assert_eq!(world.get::<Hunger>(entity).unwrap().levels(), (20.0, 4.0));
    }

    #[test]
    fn cancelling_a_hunger_change_keeps_the_old_levels_and_spends_the_exhaustion() {
        let mut world = World::new();
        world.add_observer(|mut attempt: On<HungerChangeAttempt>| attempt.cancel());
        let entity = world.spawn(Hunger::default()).id();
        drained(&mut world, entity);
        let hunger = world.get::<Hunger>(entity).unwrap();
        assert_eq!(hunger.levels(), (20.0, 5.0));
        assert_eq!(hunger.exhaustion, 0.0);
    }

    #[test]
    fn hunger_attempts_carry_the_old_and_new_levels() {
        let mut world = World::new();
        world.insert_resource(Seen::default());
        world.add_observer(|attempt: On<HungerChangeAttempt>, mut seen: bevy_ecs::prelude::ResMut<Seen>| {
            seen.0 = Some((attempt.old_food, attempt.old_saturation, attempt.new_food, attempt.new_saturation));
        });
        let entity = world.spawn(Hunger::default()).id();
        drained(&mut world, entity);
        assert_eq!(world.resource::<Seen>().0, Some((20.0, 5.0, 20.0, 4.0)));
    }

    #[derive(bevy_ecs::prelude::Resource, Default)]
    struct Seen(Option<(f32, f32, f32, f32)>);
}
