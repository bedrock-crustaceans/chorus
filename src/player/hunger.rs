use crate::Tick;
use crate::entity::components::actor_id::ActorId;
use crate::network::BedrockProtocol;
use crate::network::handler::play::PlayerInputMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSet, DamageSource, Dead, Health, health_attribute_packet};
use crate::world::block::BlockBreakMessage;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Entity, Query, RemovedComponents, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub const MAX_FOOD: f32 = 20.0;
pub const START_SATURATION: f32 = 5.0;
pub const EXHAUSTION_THRESHOLD: f32 = 4.0;
pub const HEAL_MIN_FOOD: f32 = 18.0;
pub const HEAL_INTERVAL_TICKS: u32 = 80;
pub const HEAL_AMOUNT: f32 = 1.0;
pub const HEAL_EXHAUSTION: f32 = 6.0;
pub const STARVE_INTERVAL_TICKS: u32 = 80;
pub const STARVE_DAMAGE: f32 = 1.0;
pub const STARVE_MIN_HEALTH: f32 = 1.0;
pub const SPRINT_EXHAUSTION_PER_METRE: f32 = 0.1;
pub const JUMP_EXHAUSTION: f32 = 0.05;
pub const SPRINT_JUMP_EXHAUSTION: f32 = 0.2;
pub const BREAK_EXHAUSTION: f32 = 0.005;

pub fn drains_hunger(gamemode: Gamemode) -> bool {
    matches!(gamemode, Gamemode::Survival | Gamemode::Adventure)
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
            dirty: false,
        }
    }
}

impl Hunger {
    pub fn reset(&mut self) {
        *self = Self { dirty: true, ..Self::default() };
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
        self.food = (self.food + nutrition).min(MAX_FOOD);
        self.saturation = (self.saturation + saturation).min(self.food);
        self.dirty = true;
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

    pub fn tick(&mut self, health: f32, max_health: f32, gamemode: Gamemode) -> HungerEffect {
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

        if self.food >= HEAL_MIN_FOOD && health < max_health {
            self.timer += 1;
            if self.timer >= HEAL_INTERVAL_TICKS {
                self.timer = 0;
                self.exhaustion += HEAL_EXHAUSTION;
                return HungerEffect::Heal;
            }
        } else if self.food <= 0.0 && health > STARVE_MIN_HEALTH {
            self.timer += 1;
            if self.timer >= STARVE_INTERVAL_TICKS {
                self.timer = 0;
                return HungerEffect::Starve;
            }
        } else {
            self.timer = 0;
        }
        HungerEffect::Nothing
    }

    fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

pub struct HungerPlugin;

impl Plugin for HungerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Tick,
            (
                (reset_on_respawn, exert_from_activity, tick_hunger).chain().in_set(DamageSet::Request),
                sync_hunger.in_set(DamageSet::Done),
            ),
        );
    }
}

fn hunger_attribute_packet(actor: &ActorId, hunger: &Hunger) -> BedrockProtocol {
    let attribute = |name: &str, max: f32, value: f32, default: f32| AttributeData {
        min_value: 0.0,
        max_value: max,
        current_value: value,
        default_min: 0.0,
        default_max: max,
        default_value: default,
        attribute_name: name.to_string(),
        attribute_modifiers: vec![],
    };

    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![
                attribute("minecraft:player.hunger", MAX_FOOD, hunger.food, MAX_FOOD),
                attribute("minecraft:player.saturation", MAX_FOOD, hunger.saturation, START_SATURATION),
                attribute("minecraft:player.exhaustion", 5.0, hunger.exhaustion, 0.0),
            ],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn reset_on_respawn(mut revived: RemovedComponents<Dead>, mut players: Query<&mut Hunger>) {
    for entity in revived.read() {
        if let Ok(mut hunger) = players.get_mut(entity) {
            hunger.reset();
        }
    }
}

pub fn exert_from_activity(mut inputs: MessageReader<PlayerInputMessage>, mut breaks: MessageReader<BlockBreakMessage>, mut players: Query<(&mut Hunger, &Gamemode), Without<Dead>>) {
    for input in inputs.read() {
        match *input {
            PlayerInputMessage::Actions { entity, sprinting, jumped } => {
                let Ok((mut hunger, gamemode)) = players.get_mut(entity) else {
                    continue;
                };
                if let Some(sprinting) = sprinting {
                    hunger.set_sprinting(sprinting);
                }
                if jumped {
                    hunger.jump(*gamemode);
                }
            }
            PlayerInputMessage::Moved {
                entity, from_position, to_position, ..
            } => {
                let Ok((mut hunger, gamemode)) = players.get_mut(entity) else {
                    continue;
                };
                let horizontal = (to_position - from_position).with_y(0.0);
                hunger.travel(horizontal.length(), *gamemode);
            }
        }
    }

    for broken in breaks.read() {
        if let Ok((mut hunger, gamemode)) = players.get_mut(broken.entity) {
            hunger.exert(BREAK_EXHAUSTION, *gamemode);
        }
    }
}

type Feeding = (Entity, &'static mut Hunger, &'static mut Health, &'static Gamemode, &'static mut Session, &'static ActorId);

pub fn tick_hunger(mut players: Query<Feeding, (With<Player>, Without<Dead>)>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>) {
    for (entity, mut hunger, mut health, gamemode, mut session, actor) in &mut players {
        match hunger.tick(health.current(), health.max(), *gamemode) {
            HungerEffect::Nothing => {}
            HungerEffect::Heal => {
                if health.heal(HEAL_AMOUNT) && session.get_state() == SessionState::Play {
                    session.send(health_attribute_packet(actor, &health));
                }
            }
            HungerEffect::Starve => {
                requests.write(DamageRequest {
                    id: ids.allocate(),
                    entity,
                    amount: STARVE_DAMAGE,
                    source: DamageSource::Starvation,
                });
            }
        }
    }
}

pub fn sync_hunger(mut players: Query<(&mut Hunger, &mut Session, &ActorId), With<Player>>) {
    for (mut hunger, mut session, actor) in &mut players {
        if session.get_state() == SessionState::Play && hunger.take_dirty() {
            session.send(hunger_attribute_packet(actor, &hunger));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_food(food: f32) -> Hunger {
        Hunger { food, ..Hunger::default() }
    }

    fn run(hunger: &mut Hunger, ticks: u32, health: f32) -> Vec<(u32, HungerEffect)> {
        (1..=ticks)
            .map(|tick| (tick, hunger.tick(health, 20.0, Gamemode::Survival)))
            .filter(|(_, effect)| *effect != HungerEffect::Nothing)
            .collect()
    }

    #[test]
    fn exhaustion_below_the_threshold_is_kept() {
        let mut hunger = Hunger::default();
        hunger.exert(3.9, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival);
        assert_eq!((hunger.food, hunger.saturation), (20.0, 5.0));
        assert!((hunger.exhaustion - 3.9).abs() < 1e-6);
    }

    #[test]
    fn exhaustion_drains_saturation_then_food() {
        let mut hunger = Hunger::default();
        hunger.exert(4.0, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival);
        assert_eq!((hunger.food, hunger.saturation, hunger.exhaustion), (20.0, 4.0, 0.0));

        hunger.saturation = 0.0;
        hunger.exert(8.5, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival);
        assert_eq!(hunger.food, 18.0);
        assert!((hunger.exhaustion - 0.5).abs() < 1e-6);

        hunger.food = 0.0;
        hunger.exert(4.0, Gamemode::Survival);
        hunger.tick(20.0, 20.0, Gamemode::Survival);
        assert_eq!(hunger.food, 0.0);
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
                assert_eq!(hunger.tick(10.0, 20.0, gamemode), HungerEffect::Nothing);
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
        assert!(hunger.dirty);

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
