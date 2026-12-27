pub mod sync;

use crate::level::player_data::StoredEffect;
use crate::movement::MovementEffects;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, DamageStage, Dead, Health, HealthChanged};
use crate::player::hunger::Hunger;

use crate::actor::ticking::Active;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageCursor, MessageWriter, Messages};
use bevy_ecs::prelude::{Added, Commands, Component, Entity, EntityEvent, Has, Local, Query, ResMut, With, Without, World};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub const REGENERATION_INTERVAL_TICKS: i32 = 50;
pub const POISON_INTERVAL_TICKS: i32 = 25;
pub const WITHER_INTERVAL_TICKS: i32 = 40;
pub const PERIODIC_DAMAGE: f32 = 1.0;
pub const REGENERATION_HEAL: f32 = 1.0;
pub const HUNGER_EXHAUSTION_PER_LEVEL: f32 = 0.005;
pub const INSTANT_HEALTH_BASE: f32 = 4.0;
pub const INSTANT_DAMAGE_BASE: f32 = 6.0;
pub const STRENGTH_DAMAGE_PER_LEVEL: f32 = 3.0;
pub const WEAKNESS_DAMAGE_PER_LEVEL: f32 = 4.0;
pub const RESISTANCE_PER_LEVEL: f32 = 0.2;
pub const HEALTH_BOOST_PER_LEVEL: f32 = 4.0;
pub const ABSORPTION_PER_LEVEL: f32 = 4.0;
pub const SPEED_PER_LEVEL: f32 = 0.2;
pub const SLOWNESS_PER_LEVEL: f32 = 0.15;
pub const HASTE_PER_LEVEL: f32 = 0.2;
pub const MINING_FATIGUE_FACTOR: f32 = 0.3;
pub const TICKS_PER_SECOND: i32 = 20;

const MAX_SHIFT: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EffectKind {
    Speed = 1,
    Slowness,
    Haste,
    MiningFatigue,
    Strength,
    InstantHealth,
    InstantDamage,
    JumpBoost,
    Nausea,
    Regeneration,
    Resistance,
    FireResistance,
    WaterBreathing,
    Invisibility,
    Blindness,
    NightVision,
    Hunger,
    Weakness,
    Poison,
    Wither,
    HealthBoost,
    Absorption,
    Saturation,
    Levitation,
    FatalPoison,
    ConduitPower,
    SlowFalling,
    BadOmen,
    VillageHero,
    Darkness,
    TrialOmen,
    WindCharged,
    Weaving,
    Oozing,
    Infested,
    RaidOmen,
    Freezing = 38,
}

impl EffectKind {
    pub const ALL: [EffectKind; 37] = [
        Self::Speed,
        Self::Slowness,
        Self::Haste,
        Self::MiningFatigue,
        Self::Strength,
        Self::InstantHealth,
        Self::InstantDamage,
        Self::JumpBoost,
        Self::Nausea,
        Self::Regeneration,
        Self::Resistance,
        Self::FireResistance,
        Self::WaterBreathing,
        Self::Invisibility,
        Self::Blindness,
        Self::NightVision,
        Self::Hunger,
        Self::Weakness,
        Self::Poison,
        Self::Wither,
        Self::HealthBoost,
        Self::Absorption,
        Self::Saturation,
        Self::Levitation,
        Self::FatalPoison,
        Self::ConduitPower,
        Self::SlowFalling,
        Self::BadOmen,
        Self::VillageHero,
        Self::Darkness,
        Self::TrialOmen,
        Self::WindCharged,
        Self::Weaving,
        Self::Oozing,
        Self::Infested,
        Self::RaidOmen,
        Self::Freezing,
    ];

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| i32::from(kind.id()) == id)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let name = crate::protocol::identifiers::without_default_namespace(name);
        Self::ALL.into_iter().find(|kind| kind.name().eq_ignore_ascii_case(name))
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Speed => "speed",
            Self::Slowness => "slowness",
            Self::Haste => "haste",
            Self::MiningFatigue => "mining_fatigue",
            Self::Strength => "strength",
            Self::InstantHealth => "instant_health",
            Self::InstantDamage => "instant_damage",
            Self::JumpBoost => "jump_boost",
            Self::Nausea => "nausea",
            Self::Regeneration => "regeneration",
            Self::Resistance => "resistance",
            Self::FireResistance => "fire_resistance",
            Self::WaterBreathing => "water_breathing",
            Self::Invisibility => "invisibility",
            Self::Blindness => "blindness",
            Self::NightVision => "night_vision",
            Self::Hunger => "hunger",
            Self::Weakness => "weakness",
            Self::Poison => "poison",
            Self::Wither => "wither",
            Self::HealthBoost => "health_boost",
            Self::Absorption => "absorption",
            Self::Saturation => "saturation",
            Self::Levitation => "levitation",
            Self::FatalPoison => "fatal_poison",
            Self::ConduitPower => "conduit_power",
            Self::SlowFalling => "slow_falling",
            Self::BadOmen => "bad_omen",
            Self::VillageHero => "village_hero",
            Self::Darkness => "darkness",
            Self::TrialOmen => "trial_omen",
            Self::WindCharged => "wind_charged",
            Self::Weaving => "weaving",
            Self::Oozing => "oozing",
            Self::Infested => "infested",
            Self::RaidOmen => "raid_omen",
            Self::Freezing => "freezing",
        }
    }

    pub fn translation_key(self) -> String {
        let key = match self {
            Self::Speed => "moveSpeed",
            Self::Slowness => "moveSlowdown",
            Self::Haste => "digSpeed",
            Self::MiningFatigue => "digSlowDown",
            Self::Strength => "damageBoost",
            Self::InstantHealth => "heal",
            Self::InstantDamage => "harm",
            Self::JumpBoost => "jump",
            Self::Nausea => "confusion",
            Self::Regeneration => "regeneration",
            Self::Resistance => "resistance",
            Self::FireResistance => "fireResistance",
            Self::WaterBreathing => "waterBreathing",
            Self::Invisibility => "invisibility",
            Self::Blindness => "blindness",
            Self::NightVision => "nightVision",
            Self::Hunger => "hunger",
            Self::Weakness => "weakness",
            Self::Poison | Self::FatalPoison => "poison",
            Self::Wither => "wither",
            Self::HealthBoost => "healthBoost",
            Self::Absorption => "absorption",
            Self::Saturation => "saturation",
            Self::Levitation => "levitation",
            Self::ConduitPower => "conduitPower",
            Self::SlowFalling => "slowFalling",
            Self::BadOmen => "badOmen",
            Self::VillageHero => "villageHero",
            Self::Darkness => "darkness",
            _ => return self.name().to_owned(),
        };
        format!("%potion.{key}")
    }

    pub const fn is_instant(self) -> bool {
        matches!(self, Self::InstantHealth | Self::InstantDamage)
    }

    pub const fn is_harmful(self) -> bool {
        matches!(
            self,
            Self::Slowness
                | Self::MiningFatigue
                | Self::InstantDamage
                | Self::Nausea
                | Self::Blindness
                | Self::Hunger
                | Self::Weakness
                | Self::Poison
                | Self::Wither
                | Self::Levitation
                | Self::FatalPoison
                | Self::Darkness
                | Self::WindCharged
                | Self::Weaving
                | Self::Oozing
                | Self::Infested
                | Self::Freezing
        )
    }

    pub const fn pauses_movement_corrections(self) -> bool {
        matches!(self, Self::Speed | Self::Slowness | Self::JumpBoost | Self::Levitation | Self::SlowFalling | Self::Weaving)
    }

    const fn touches_movement(self) -> bool {
        matches!(self, Self::Speed | Self::Slowness)
    }

    const fn touches_health(self) -> bool {
        matches!(self, Self::HealthBoost | Self::Absorption)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveEffect {
    pub amplifier: u8,
    pub remaining: i32,
    pub ambient: bool,
    pub show_particles: bool,
}

impl ActiveEffect {
    pub const INFINITE: i32 = -1;

    pub fn new(amplifier: u8, remaining: i32) -> Self {
        Self {
            amplifier,
            remaining,
            ambient: false,
            show_particles: true,
        }
    }

    pub fn level(&self) -> u32 {
        u32::from(self.amplifier) + 1
    }

    pub fn is_infinite(&self) -> bool {
        self.remaining < 0
    }

    fn lasting(&self) -> i32 {
        if self.is_infinite() { i32::MAX } else { self.remaining }
    }

    fn tick_down(&mut self) -> bool {
        if self.is_infinite() {
            return false;
        }
        self.remaining -= 1;
        self.remaining <= 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectChange {
    Added,
    Updated,
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectTick {
    Heal(f32),
    Hurt { source: DamageSource, lethal: bool },
    Exhaust(f32),
    Feed(f32),
}

pub fn periodic_due(base_interval: i32, amplifier: u8, remaining: i32) -> bool {
    let interval = base_interval >> u32::from(amplifier).min(MAX_SHIFT);
    interval <= 0 || remaining % interval == 0
}

pub fn instant_health_amount(amplifier: u8) -> f32 {
    INSTANT_HEALTH_BASE * 2f32.powi(i32::from(amplifier).min(MAX_SHIFT as i32))
}

pub fn instant_damage_amount(amplifier: u8) -> f32 {
    INSTANT_DAMAGE_BASE * 2f32.powi(i32::from(amplifier).min(MAX_SHIFT as i32))
}

pub fn seconds_to_ticks(seconds: i32) -> i32 {
    seconds.saturating_mul(TICKS_PER_SECOND)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstantEffect {
    pub kind: EffectKind,
    pub amplifier: u8,
    pub scale: f32,
    pub owner: Option<Entity>,
}

#[derive(Component, Default, Clone, Debug)]
pub struct Effects {
    active: BTreeMap<EffectKind, ActiveEffect>,
    hidden: BTreeMap<EffectKind, Vec<ActiveEffect>>,
    changes: Vec<(EffectKind, EffectChange)>,
    instants: Vec<InstantEffect>,
    movement_dirty: bool,
    health_dirty: bool,
    absorption_change: Option<AbsorptionChange>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AbsorptionChange {
    Set(f32),
    Add(f32),
}

impl Effects {
    pub fn restore(stored: &[StoredEffect]) -> Self {
        let mut effects = Self::default();
        for stored in stored {
            let Some(kind) = EffectKind::from_id(i32::from(stored.id)).filter(|kind| !kind.is_instant()) else {
                continue;
            };
            effects.set(
                kind,
                ActiveEffect {
                    amplifier: stored.amplifier,
                    remaining: stored.duration,
                    ambient: stored.ambient,
                    show_particles: stored.show_particles,
                },
            );
        }
        effects
    }

    pub fn to_stored(&self) -> Vec<StoredEffect> {
        self.active
            .iter()
            .map(|(kind, effect)| StoredEffect {
                id: kind.id(),
                amplifier: effect.amplifier,
                duration: effect.remaining,
                show_particles: effect.show_particles,
                ambient: effect.ambient,
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn get(&self, kind: EffectKind) -> Option<&ActiveEffect> {
        self.active.get(&kind)
    }

    pub fn iter(&self) -> impl Iterator<Item = (EffectKind, &ActiveEffect)> {
        self.active.iter().map(|(kind, effect)| (*kind, effect))
    }

    pub fn level(&self, kind: EffectKind) -> u32 {
        self.get(kind).map_or(0, ActiveEffect::level)
    }

    pub fn set(&mut self, kind: EffectKind, effect: ActiveEffect) {
        if kind.is_instant() {
            self.apply_instant(kind, effect.amplifier, 1.0, None);
            return;
        }
        if effect.remaining == 0 {
            self.remove(kind);
            return;
        }
        let change = if self.active.insert(kind, effect).is_some() { EffectChange::Updated } else { EffectChange::Added };
        if kind == EffectKind::Absorption {
            match change {
                EffectChange::Updated => self.refill_absorption(),
                _ => self.absorption_change = Some(AbsorptionChange::Set(self.absorption())),
            }
        }
        self.changes.push((kind, change));
        self.movement_dirty |= kind.touches_movement();
        self.health_dirty |= kind.touches_health();
    }

    fn refill_absorption(&mut self) {
        let amount = self.absorption();
        self.absorption_change = Some(match self.absorption_change {
            Some(AbsorptionChange::Set(pending)) => AbsorptionChange::Set(pending + amount),
            Some(AbsorptionChange::Add(pending)) => AbsorptionChange::Add(pending + amount),
            None => AbsorptionChange::Add(amount),
        });
        self.health_dirty = true;
    }

    pub fn apply_instant(&mut self, kind: EffectKind, amplifier: u8, scale: f32, owner: Option<Entity>) {
        if kind.is_instant() {
            self.instants.push(InstantEffect { kind, amplifier, scale, owner });
        }
    }

    pub fn give(&mut self, kind: EffectKind, dose: EffectDose, source: Option<Entity>) {
        match dose {
            EffectDose::Lasting(effect) => {
                self.apply(kind, effect);
            }
            EffectDose::Instant { amplifier, scale } => self.apply_instant(kind, amplifier, scale, source),
        }
    }

    pub fn apply(&mut self, kind: EffectKind, effect: ActiveEffect) -> bool {
        let Some(current) = self.active.get(&kind).copied() else {
            self.set(kind, effect);
            return true;
        };
        let replaced = match effect.amplifier.cmp(&current.amplifier) {
            Ordering::Greater => {
                if effect.lasting() < current.lasting() {
                    self.hide(kind, current);
                }
                self.set(kind, effect);
                true
            }
            Ordering::Equal if effect.lasting() > current.lasting() => {
                self.set(kind, effect);
                true
            }
            Ordering::Equal => false,
            Ordering::Less => {
                if effect.lasting() >= current.lasting() {
                    self.hide(kind, effect);
                }
                false
            }
        };
        if !replaced && kind == EffectKind::Absorption {
            self.refill_absorption();
        }
        replaced
    }

    fn hide(&mut self, kind: EffectKind, effect: ActiveEffect) {
        let hidden = self.hidden.entry(kind).or_default();
        match hidden.iter_mut().find(|other| other.amplifier == effect.amplifier) {
            Some(other) if effect.lasting() > other.lasting() => other.remaining = effect.remaining,
            Some(_) => {}
            None => hidden.push(effect),
        }
    }

    pub fn remove(&mut self, kind: EffectKind) -> bool {
        self.hidden.remove(&kind);
        if self.active.remove(&kind).is_none() {
            return false;
        }
        if kind == EffectKind::Absorption {
            self.absorption_change = Some(AbsorptionChange::Set(0.0));
        }
        self.changes.push((kind, EffectChange::Removed));
        self.movement_dirty |= kind.touches_movement();
        self.health_dirty |= kind.touches_health();
        true
    }

    pub fn clear(&mut self) -> usize {
        let kinds: Vec<EffectKind> = self.active.keys().copied().collect();
        kinds.into_iter().filter(|kind| self.remove(*kind)).count()
    }

    pub fn due(&self) -> Vec<EffectTick> {
        self.active
            .iter()
            .filter_map(|(kind, effect)| {
                let (amplifier, remaining) = (effect.amplifier, effect.remaining);
                match kind {
                    EffectKind::Regeneration if periodic_due(REGENERATION_INTERVAL_TICKS, amplifier, remaining) => Some(EffectTick::Heal(REGENERATION_HEAL)),
                    EffectKind::Poison if periodic_due(POISON_INTERVAL_TICKS, amplifier, remaining) => Some(EffectTick::Hurt {
                        source: DamageSource::Poison,
                        lethal: false,
                    }),
                    EffectKind::FatalPoison if periodic_due(POISON_INTERVAL_TICKS, amplifier, remaining) => Some(EffectTick::Hurt {
                        source: DamageSource::Poison,
                        lethal: true,
                    }),
                    EffectKind::Wither if periodic_due(WITHER_INTERVAL_TICKS, amplifier, remaining) => Some(EffectTick::Hurt {
                        source: DamageSource::Wither,
                        lethal: true,
                    }),
                    EffectKind::Hunger => Some(EffectTick::Exhaust(HUNGER_EXHAUSTION_PER_LEVEL * effect.level() as f32)),
                    EffectKind::Saturation => Some(EffectTick::Feed(effect.level() as f32)),
                    _ => None,
                }
            })
            .collect()
    }

    pub fn advance(&mut self) {
        for hidden in self.hidden.values_mut() {
            hidden.retain_mut(|effect| !effect.tick_down());
        }
        self.hidden.retain(|_, hidden| !hidden.is_empty());
        let mut expired = Vec::new();
        for (kind, effect) in &mut self.active {
            if effect.tick_down() {
                expired.push(*kind);
            }
        }
        for kind in expired {
            match self.hidden.get_mut(&kind).filter(|hidden| !hidden.is_empty()).map(|hidden| hidden.remove(0)) {
                Some(resumed) => {
                    self.active.remove(&kind);
                    self.set(kind, resumed);
                }
                None => {
                    self.remove(kind);
                }
            }
        }
    }

    pub fn attack_bonus(&self) -> f32 {
        self.level(EffectKind::Strength) as f32 * STRENGTH_DAMAGE_PER_LEVEL - self.level(EffectKind::Weakness) as f32 * WEAKNESS_DAMAGE_PER_LEVEL
    }

    pub fn reduce_damage(&self, source: DamageSource, amount: f32) -> f32 {
        if source.is_fire() && self.get(EffectKind::FireResistance).is_some() {
            return 0.0;
        }
        if source.bypasses_resistance() {
            return amount;
        }
        amount * (1.0 - self.level(EffectKind::Resistance) as f32 * RESISTANCE_PER_LEVEL).max(0.0)
    }

    pub fn mining_multiplier(&self) -> f32 {
        let haste = 1.0 + self.level(EffectKind::Haste) as f32 * HASTE_PER_LEVEL;
        let fatigue = match self.level(EffectKind::MiningFatigue) {
            0 => 1.0,
            level => MINING_FATIGUE_FACTOR.powi(level.min(5) as i32),
        };
        haste * fatigue
    }

    pub fn movement_multiplier(&self) -> f32 {
        let speed = 1.0 + self.level(EffectKind::Speed) as f32 * SPEED_PER_LEVEL;
        let slowness = (1.0 - self.level(EffectKind::Slowness) as f32 * SLOWNESS_PER_LEVEL).max(0.0);
        speed * slowness
    }

    pub fn apply_to_movement(&self, movement: &mut MovementEffects) {
        let amplifier = |kind| self.get(kind).map(|effect| effect.amplifier);
        movement.speed = amplifier(EffectKind::Speed);
        movement.slowness = amplifier(EffectKind::Slowness);
        movement.jump_boost = amplifier(EffectKind::JumpBoost);
        movement.levitation = amplifier(EffectKind::Levitation);
        movement.slow_falling = self.get(EffectKind::SlowFalling).is_some();
        movement.weaving = self.get(EffectKind::Weaving).is_some();
    }

    pub fn jump_boost_level(&self) -> f32 {
        self.level(EffectKind::JumpBoost) as f32
    }

    pub fn fall_forgiveness(&self) -> f32 {
        if self.get(EffectKind::SlowFalling).is_some() {
            f32::INFINITY
        } else {
            self.level(EffectKind::JumpBoost) as f32
        }
    }

    pub fn has_pending(&self) -> bool {
        !self.changes.is_empty() || self.movement_dirty
    }

    pub fn take_changes(&mut self) -> Vec<(EffectKind, EffectChange)> {
        std::mem::take(&mut self.changes)
    }

    fn take_instants(&mut self) -> Vec<InstantEffect> {
        std::mem::take(&mut self.instants)
    }

    pub fn take_movement_dirty(&mut self) -> bool {
        std::mem::take(&mut self.movement_dirty)
    }

    pub fn take_absorption_change(&mut self) -> Option<AbsorptionChange> {
        self.absorption_change.take()
    }

    pub fn take_health_dirty(&mut self) -> bool {
        std::mem::take(&mut self.health_dirty)
    }

    pub fn max_health_bonus(&self) -> f32 {
        self.level(EffectKind::HealthBoost) as f32 * HEALTH_BOOST_PER_LEVEL
    }

    pub fn absorption(&self) -> f32 {
        self.level(EffectKind::Absorption) as f32 * ABSORPTION_PER_LEVEL
    }
}

pub struct EffectPlugin;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectDose {
    Lasting(ActiveEffect),
    Instant { amplifier: u8, scale: f32 },
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct EffectRequest {
    pub entity: Entity,
    pub kind: EffectKind,
    pub dose: EffectDose,
    pub source: Option<Entity>,
    pub carrier: Option<Entity>,
}

impl EffectRequest {
    pub fn new(entity: Entity, kind: EffectKind, dose: EffectDose, source: Option<Entity>) -> Self {
        Self {
            entity,
            kind,
            dose,
            source,
            carrier: None,
        }
    }

    pub fn carried_by(self, carrier: Entity) -> Self {
        Self { carrier: Some(carrier), ..self }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct EffectGiven(pub EffectRequest);

#[derive(EntityEvent, Clone, Debug)]
pub struct EffectAttempt {
    #[event_target]
    pub entity: Entity,
    pub kind: EffectKind,
    pub dose: EffectDose,
    pub source: Option<Entity>,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(EffectAttempt);

impl EffectAttempt {
    pub fn new(entity: Entity, kind: EffectKind, dose: EffectDose, source: Option<Entity>) -> Self {
        Self {
            entity,
            kind,
            dose,
            source,
            cancelled: None,
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectSystems {
    Requests,
}

pub fn apply_effect_requests(world: &mut World, mut cursor: Local<MessageCursor<EffectRequest>>) {
    let requests: Vec<EffectRequest> = cursor.read(world.resource::<Messages<EffectRequest>>()).copied().collect();
    for request in requests {
        let mut attempt = EffectAttempt::new(request.entity, request.kind, request.dose, request.source);
        world.trigger_ref(&mut attempt);
        if attempt.is_cancelled() {
            continue;
        }
        if let Some(mut effects) = world.get_mut::<Effects>(request.entity) {
            effects.give(attempt.kind, attempt.dose, attempt.source);
            world.write_message(EffectGiven(EffectRequest {
                kind: attempt.kind,
                dose: attempt.dose,
                source: attempt.source,
                ..request
            }));
        }
    }
}

impl Plugin for EffectPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, Effects>();
        app.add_message::<EffectRequest>()
            .add_message::<EffectGiven>()
            .add_systems(crate::schedule::Actors, apply_effect_requests.in_set(EffectSystems::Requests).in_set(crate::schedule::ActorStage::Tick));
        app.add_systems(
            crate::schedule::Actors,
            (
                (apply_instant_effects, tick_effects, apply_health_effects).chain().in_set(DamageStage::Request),
                clear_on_death.in_set(DamageStage::Done),
            ),
        )
        .add_systems(
            crate::schedule::Actors,
            (sync::sync_effects, sync::broadcast_visible_effects.after(sync::sync_effects)).in_set(crate::schedule::SyncStage::State),
        );
    }
}

type Instant = (Entity, &'static mut Effects, &'static mut Health);

pub fn apply_health_effects(mut targets: Query<(Entity, &mut Effects, &mut Health), Without<Dead>>, mut changed: MessageWriter<HealthChanged>) {
    for (entity, mut effects, mut health) in &mut targets {
        if effects.take_health_dirty() {
            health.set_max_bonus(effects.max_health_bonus());
            match effects.take_absorption_change() {
                Some(AbsorptionChange::Set(amount)) => health.set_absorption(amount),
                Some(AbsorptionChange::Add(amount)) => {
                    let total = health.absorption() + amount;
                    health.set_absorption(total);
                }
                None => {}
            }
            changed.write(HealthChanged { entity });
        }
    }
}

pub fn apply_instant_effects(mut targets: Query<(Instant, Has<Dead>)>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>, mut healed: MessageWriter<HealthChanged>) {
    for ((entity, mut effects, mut health), dead) in &mut targets {
        if effects.instants.is_empty() {
            continue;
        }
        if dead {
            effects.instants.clear();
            continue;
        }
        for instant in effects.take_instants() {
            match instant.kind {
                EffectKind::InstantHealth => {
                    if health.current() < health.max() {
                        health.heal(instant_health_amount(instant.amplifier) * instant.scale);
                        healed.write(HealthChanged { entity });
                    }
                }
                _ => {
                    let source = instant.owner.map_or(DamageSource::Magic, DamageSource::IndirectMagic);
                    requests.write(DamageRequest::new(ids.allocate(), entity, instant_damage_amount(instant.amplifier) * instant.scale, source));
                }
            }
        }
    }
}

type EffectHolder = (Entity, &'static mut Effects, &'static mut Health, Option<&'static Gamemode>, Option<&'static mut Hunger>);

pub fn tick_effects(
    mut targets: Query<EffectHolder, (Without<Dead>, With<Active>)>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut healed: MessageWriter<HealthChanged>,
    mut commands: Commands,
) {
    for (entity, mut effects, mut health, gamemode, mut hunger) in &mut targets {
        if effects.is_empty() {
            continue;
        }
        for action in effects.due() {
            match action {
                EffectTick::Heal(amount) => {
                    if health.current() < health.max() && health.heal(amount) {
                        healed.write(HealthChanged { entity });
                    }
                }
                EffectTick::Hurt { source, lethal } => {
                    if lethal || health.current() > PERIODIC_DAMAGE {
                        requests.write(DamageRequest::new(ids.allocate(), entity, PERIODIC_DAMAGE, source));
                    }
                }
                EffectTick::Exhaust(amount) => {
                    if let Some(hunger) = hunger.as_mut() {
                        hunger.exert(amount, gamemode.copied().unwrap_or_default());
                    }
                }
                EffectTick::Feed(amount) => {
                    if let Some(hunger) = hunger.as_mut() {
                        let before = hunger.levels();
                        hunger.eat(amount, amount);
                        hunger.review_change(entity, before, &mut commands);
                    }
                }
            }
        }
        effects.advance();
    }
}

pub fn clear_on_death(mut dead: Query<&mut Effects, Added<Dead>>) {
    for mut effects in &mut dead {
        effects.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub kind: EffectKind,
    pub active: ActiveEffect,
}

impl Effect {
    pub fn new(kind: EffectKind) -> Self {
        Self {
            kind,
            active: ActiveEffect::new(0, seconds_to_ticks(30)),
        }
    }

    pub fn amplifier(mut self, amplifier: u8) -> Self {
        self.active.amplifier = amplifier;
        self
    }

    pub fn ticks(mut self, ticks: i32) -> Self {
        self.active.remaining = ticks;
        self
    }

    pub fn seconds(self, seconds: i32) -> Self {
        self.ticks(seconds_to_ticks(seconds))
    }

    pub fn particles(mut self, show: bool) -> Self {
        self.active.show_particles = show;
        self
    }

    pub fn ambient(mut self, ambient: bool) -> Self {
        self.active.ambient = ambient;
        self
    }
}

pub trait EffectCommandsExt {
    fn add_effect(&mut self, effect: Effect) -> &mut Self;
    fn remove_effect(&mut self, kind: EffectKind) -> &mut Self;
    fn clear_effects(&mut self) -> &mut Self;
}

impl EffectCommandsExt for bevy_ecs::prelude::EntityCommands<'_> {
    fn add_effect(&mut self, effect: Effect) -> &mut Self {
        self.queue(move |mut entity: bevy_ecs::prelude::EntityWorldMut| {
            if let Some(mut effects) = entity.get_mut::<Effects>() {
                effects.set(effect.kind, effect.active);
            }
        })
    }

    fn remove_effect(&mut self, kind: EffectKind) -> &mut Self {
        self.queue(move |mut entity: bevy_ecs::prelude::EntityWorldMut| {
            if let Some(mut effects) = entity.get_mut::<Effects>() {
                effects.remove(kind);
            }
        })
    }

    fn clear_effects(&mut self) -> &mut Self {
        self.queue(|mut entity: bevy_ecs::prelude::EntityWorldMut| {
            if let Some(mut effects) = entity.get_mut::<Effects>() {
                effects.clear();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_vanilla_harmful_effects_are_harmful() {
        let harmful: Vec<EffectKind> = EffectKind::ALL.into_iter().filter(|kind| kind.is_harmful()).collect();
        assert_eq!(harmful.len(), 17);
        assert!(EffectKind::Poison.is_harmful() && EffectKind::InstantDamage.is_harmful());
        assert!(!EffectKind::Regeneration.is_harmful() && !EffectKind::InstantHealth.is_harmful() && !EffectKind::BadOmen.is_harmful());
    }

    #[test]
    fn effect_requests_apply_unless_an_attempt_is_cancelled() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<Messages<EffectRequest>>();
        world.init_resource::<Messages<EffectGiven>>();
        world.add_observer(|mut attempt: bevy_ecs::prelude::On<EffectAttempt>| {
            if attempt.kind == EffectKind::Poison {
                attempt.cancel();
            }
        });
        let thrower = world.spawn_empty().id();
        let target = world.spawn(Effects::default()).id();
        let lasting = |kind| EffectRequest::new(target, kind, EffectDose::Lasting(ActiveEffect::new(1, 200)), Some(thrower));
        world.write_message(lasting(EffectKind::Poison));
        world.write_message(lasting(EffectKind::Slowness));
        world.write_message(EffectRequest::new(target, EffectKind::InstantDamage, EffectDose::Instant { amplifier: 0, scale: 1.0 }, Some(thrower)));
        world.run_system_once(apply_effect_requests).unwrap();
        let mut effects = world.get_mut::<Effects>(target).unwrap();
        assert!(effects.get(EffectKind::Poison).is_none());
        assert_eq!(effects.get(EffectKind::Slowness), Some(&ActiveEffect::new(1, 200)));
        let instants: Vec<(EffectKind, Option<Entity>)> = effects.take_instants().into_iter().map(|instant| (instant.kind, instant.owner)).collect();
        assert_eq!(instants, vec![(EffectKind::InstantDamage, Some(thrower))]);
    }

    fn heals_over(effects: &mut Effects, ticks: i32) -> usize {
        (0..ticks)
            .map(|_| {
                let due = effects.due().into_iter().filter(|action| matches!(action, EffectTick::Heal(_))).count();
                effects.advance();
                due
            })
            .sum()
    }

    fn hurts_over(effects: &mut Effects, ticks: i32) -> usize {
        (0..ticks)
            .map(|_| {
                let due = effects.due().into_iter().filter(|action| matches!(action, EffectTick::Hurt { .. })).count();
                effects.advance();
                due
            })
            .sum()
    }

    #[test]
    fn an_infinite_effect_lasts_until_removed_and_outlasts_any_duration() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Speed, ActiveEffect::new(2, ActiveEffect::INFINITE));
        for _ in 0..1000 {
            effects.advance();
        }
        assert_eq!(effects.get(EffectKind::Speed).map(|effect| effect.amplifier), Some(2));
        assert!(!effects.apply(EffectKind::Speed, ActiveEffect::new(2, 1_000_000)));
        assert!(effects.remove(EffectKind::Speed));
    }

    #[test]
    fn the_table_has_unique_sequential_ids_and_names() {
        for (index, kind) in EffectKind::ALL.iter().enumerate() {
            let expected = if *kind == EffectKind::Freezing { 38 } else { index + 1 };
            assert_eq!(usize::from(kind.id()), expected);
            assert_eq!(EffectKind::from_id(i32::from(kind.id())), Some(*kind));
            assert_eq!(EffectKind::from_name(kind.name()), Some(*kind));
        }
        let mut names: Vec<_> = EffectKind::ALL.iter().map(|kind| kind.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), EffectKind::ALL.len());
        assert_eq!(EffectKind::from_name("minecraft:Speed"), Some(EffectKind::Speed));
        assert_eq!(
            (EffectKind::Speed.id(), EffectKind::Regeneration.id(), EffectKind::Wither.id(), EffectKind::SlowFalling.id()),
            (1, 10, 20, 27)
        );
        assert_eq!(EffectKind::from_id(0), None);
        assert_eq!(EffectKind::from_id(99), None);
        assert_eq!(EffectKind::from_name("nothing"), None);
    }

    #[test]
    fn translation_keys_are_resolved_by_the_client() {
        assert_eq!(EffectKind::Speed.translation_key(), "%potion.moveSpeed");
        assert_eq!(EffectKind::FatalPoison.translation_key(), "%potion.poison");
        assert_eq!(EffectKind::Oozing.translation_key(), "oozing");
    }

    #[test]
    fn effects_expire_and_report_the_removal() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Strength, ActiveEffect::new(0, 3));
        assert_eq!(effects.take_changes(), vec![(EffectKind::Strength, EffectChange::Added)]);

        effects.advance();
        effects.advance();
        assert_eq!(effects.level(EffectKind::Strength), 1);
        assert!(effects.take_changes().is_empty());

        effects.advance();
        assert!(effects.is_empty());
        assert_eq!(effects.take_changes(), vec![(EffectKind::Strength, EffectChange::Removed)]);
    }

    #[test]
    fn setting_again_updates_and_apply_only_takes_stronger_or_longer_effects() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Speed, ActiveEffect::new(1, 100));
        effects.take_changes();

        assert!(!effects.apply(EffectKind::Speed, ActiveEffect::new(0, 1000)));
        assert!(!effects.apply(EffectKind::Speed, ActiveEffect::new(1, 100)));
        assert!(effects.apply(EffectKind::Speed, ActiveEffect::new(1, 200)));
        assert!(effects.apply(EffectKind::Speed, ActiveEffect::new(2, 10)));
        assert_eq!(effects.get(EffectKind::Speed).map(|effect| (effect.amplifier, effect.remaining)), Some((2, 10)));
        assert_eq!(effects.take_changes(), vec![(EffectKind::Speed, EffectChange::Updated); 2]);

        effects.set(EffectKind::Speed, ActiveEffect::new(0, 50));
        assert_eq!(effects.level(EffectKind::Speed), 1);
    }

    #[test]
    fn a_weaker_longer_effect_resumes_when_the_stronger_one_ends() {
        let mut effects = Effects::default();
        effects.apply(EffectKind::Speed, ActiveEffect::new(0, 100));
        effects.apply(EffectKind::Speed, ActiveEffect::new(1, 10));
        effects.apply(EffectKind::Slowness, ActiveEffect::new(1, 5));
        effects.apply(EffectKind::Slowness, ActiveEffect::new(0, 50));
        for _ in 0..10 {
            effects.advance();
        }
        assert_eq!(effects.get(EffectKind::Speed).map(|effect| (effect.amplifier, effect.remaining)), Some((0, 90)));
        assert_eq!(effects.get(EffectKind::Slowness).map(|effect| (effect.amplifier, effect.remaining)), Some((0, 40)));

        effects.apply(EffectKind::Speed, ActiveEffect::new(2, 5));
        assert!(effects.remove(EffectKind::Speed));
        effects.advance();
        assert!(effects.get(EffectKind::Speed).is_none());
    }

    #[test]
    fn removing_and_clearing_queue_removals() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Speed, ActiveEffect::new(0, 100));
        effects.set(EffectKind::Haste, ActiveEffect::new(0, 100));
        effects.take_changes();

        assert!(!effects.remove(EffectKind::Weakness));
        assert!(effects.remove(EffectKind::Speed));
        assert_eq!(effects.clear(), 1);
        assert!(effects.is_empty());
        assert_eq!(effects.take_changes(), vec![(EffectKind::Speed, EffectChange::Removed), (EffectKind::Haste, EffectChange::Removed)]);
        effects.set(EffectKind::Haste, ActiveEffect::new(0, 0));
        assert!(effects.is_empty());
    }

    #[test]
    fn owned_instant_damage_is_indirect_magic_from_the_owner() {
        let mut effects = Effects::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        effects.apply_instant(EffectKind::InstantDamage, 0, 0.5, Some(owner));
        let instant = effects.take_instants()[0];
        assert_eq!(instant.owner, Some(owner));
        assert_eq!(instant.owner.map_or(DamageSource::Magic, DamageSource::IndirectMagic), DamageSource::IndirectMagic(owner));
        assert_eq!(instant.scale, 0.5);
    }

    #[test]
    fn instant_effects_are_queued_instead_of_stored() {
        let mut effects = Effects::default();
        effects.set(EffectKind::InstantHealth, ActiveEffect::new(1, 1));
        assert!(effects.is_empty());
        assert!(effects.take_changes().is_empty());
        assert_eq!(
            effects.take_instants(),
            vec![InstantEffect {
                kind: EffectKind::InstantHealth,
                amplifier: 1,
                scale: 1.0,
                owner: None,
            }]
        );
        assert_eq!(
            (instant_health_amount(0), instant_health_amount(1), instant_damage_amount(0), instant_damage_amount(2)),
            (4.0, 8.0, 6.0, 24.0)
        );
        assert!(instant_damage_amount(255).is_finite());
    }

    #[test]
    fn regeneration_heals_every_fifty_ticks_halving_per_level() {
        for (amplifier, expected) in [(0, 4), (1, 8), (2, 16), (3, 33)] {
            let mut effects = Effects::default();
            effects.set(EffectKind::Regeneration, ActiveEffect::new(amplifier, 200));
            assert_eq!(heals_over(&mut effects, 200), expected, "amplifier {amplifier}");
        }
        let mut effects = Effects::default();
        effects.set(EffectKind::Regeneration, ActiveEffect::new(6, 40));
        assert_eq!(heals_over(&mut effects, 40), 40);
    }

    #[test]
    fn poison_and_wither_tick_at_their_own_rates_and_poison_cannot_kill() {
        let mut poison = Effects::default();
        poison.set(EffectKind::Poison, ActiveEffect::new(0, 200));
        assert_eq!(hurts_over(&mut poison, 200), 8);

        let mut wither = Effects::default();
        wither.set(EffectKind::Wither, ActiveEffect::new(1, 200));
        assert_eq!(hurts_over(&mut wither, 200), 10);

        let mut effects = Effects::default();
        effects.set(EffectKind::Poison, ActiveEffect::new(0, 25));
        effects.set(EffectKind::FatalPoison, ActiveEffect::new(0, 25));
        effects.set(EffectKind::Wither, ActiveEffect::new(0, 40));
        let due = effects.due();
        assert!(due.contains(&EffectTick::Hurt {
            source: DamageSource::Poison,
            lethal: false
        }));
        assert!(due.contains(&EffectTick::Hurt {
            source: DamageSource::Poison,
            lethal: true
        }));
        assert!(due.contains(&EffectTick::Hurt {
            source: DamageSource::Wither,
            lethal: true
        }));
    }

    #[test]
    fn hunger_and_saturation_scale_with_the_level() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Hunger, ActiveEffect::new(1, 100));
        effects.set(EffectKind::Saturation, ActiveEffect::new(2, 100));
        let due = effects.due();
        assert!(due.contains(&EffectTick::Exhaust(0.01)));
        assert!(due.contains(&EffectTick::Feed(3.0)));
    }

    #[test]
    fn active_effects_reach_the_movement_simulation_and_leave_equipment_alone() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Speed, ActiveEffect::new(1, 100));
        effects.set(EffectKind::SlowFalling, ActiveEffect::new(0, 100));
        let mut movement = MovementEffects {
            depth_strider: 3,
            slowness: Some(2),
            ..MovementEffects::default()
        };
        effects.apply_to_movement(&mut movement);
        assert_eq!((movement.speed, movement.slowness, movement.slow_falling, movement.depth_strider), (Some(1), None, true, 3));
    }

    #[test]
    fn modifiers_follow_the_levels() {
        let mut effects = Effects::default();
        assert_eq!((effects.attack_bonus(), effects.mining_multiplier(), effects.movement_multiplier()), (0.0, 1.0, 1.0));

        effects.set(EffectKind::Strength, ActiveEffect::new(1, 100));
        assert_eq!(effects.attack_bonus(), 6.0);
        effects.set(EffectKind::Weakness, ActiveEffect::new(0, 100));
        assert_eq!(effects.attack_bonus(), 2.0);

        effects.set(EffectKind::Haste, ActiveEffect::new(1, 100));
        assert!((effects.mining_multiplier() - 1.4).abs() < 1e-6);
        effects.set(EffectKind::MiningFatigue, ActiveEffect::new(0, 100));
        assert!((effects.mining_multiplier() - 1.4 * 0.3).abs() < 1e-6);

        effects.set(EffectKind::Speed, ActiveEffect::new(1, 100));
        effects.set(EffectKind::Slowness, ActiveEffect::new(0, 100));
        assert!((effects.movement_multiplier() - 1.4 * 0.85).abs() < 1e-6);
        effects.set(EffectKind::Slowness, ActiveEffect::new(6, 100));
        assert_eq!(effects.movement_multiplier(), 0.0);

        effects.set(EffectKind::JumpBoost, ActiveEffect::new(1, 100));
        assert_eq!(effects.level(EffectKind::JumpBoost), 2);
        assert_eq!(effects.fall_forgiveness(), 2.0);
        effects.set(EffectKind::SlowFalling, ActiveEffect::new(0, 100));
        assert!(effects.fall_forgiveness().is_infinite());
    }

    #[test]
    fn health_boost_and_absorption_give_four_points_per_level() {
        let mut effects = Effects::default();
        assert!(!effects.take_health_dirty());
        effects.set(EffectKind::HealthBoost, ActiveEffect::new(1, 100));
        effects.set(EffectKind::Absorption, ActiveEffect::new(0, 100));
        assert!(effects.take_health_dirty());
        assert_eq!((effects.max_health_bonus(), effects.absorption()), (8.0, 4.0));
        effects.remove(EffectKind::Absorption);
        assert!(effects.take_health_dirty());
        assert_eq!(effects.absorption(), 0.0);
    }

    #[test]
    fn reapplying_absorption_while_active_adds_to_it() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Absorption, ActiveEffect::new(0, 100));
        assert_eq!(effects.take_absorption_change(), Some(AbsorptionChange::Set(4.0)));
        assert!(effects.apply(EffectKind::Absorption, ActiveEffect::new(0, 2400)));
        assert_eq!(effects.take_absorption_change(), Some(AbsorptionChange::Add(4.0)));
        effects.remove(EffectKind::Absorption);
        assert_eq!(effects.take_absorption_change(), Some(AbsorptionChange::Set(0.0)));
    }

    #[test]
    fn weaker_or_shorter_absorption_refills_the_active_level() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Absorption, ActiveEffect::new(3, 2400));
        effects.take_absorption_change();
        effects.take_health_dirty();
        for (amplifier, duration) in [(0, 2400), (0, 100), (3, 100)] {
            assert!(!effects.apply(EffectKind::Absorption, ActiveEffect::new(amplifier, duration)));
            assert!(effects.take_health_dirty());
            assert_eq!(effects.take_absorption_change(), Some(AbsorptionChange::Add(16.0)));
            assert_eq!(effects.level(EffectKind::Absorption), 4);
        }
    }

    #[test]
    fn absorption_stacks_up_to_its_maximum() {
        let mut app = App::new();
        app.add_message::<HealthChanged>().add_systems(bevy_app::Update, apply_health_effects);
        let target = app.world_mut().spawn((Effects::default(), Health::default())).id();
        let mut eat = |amplifier| {
            app.world_mut().get_mut::<Effects>(target).unwrap().apply(EffectKind::Absorption, ActiveEffect::new(amplifier, 2400));
            app.update();
            app.world().get::<Health>(target).unwrap().absorption()
        };
        assert_eq!([eat(0), eat(0), eat(0), eat(0), eat(0)], [4.0, 8.0, 12.0, 16.0, 16.0]);
        assert_eq!(eat(3), 16.0);
        app.world_mut().get_mut::<Health>(target).unwrap().set_absorption(1.0);
        app.world_mut().get_mut::<Effects>(target).unwrap().apply(EffectKind::Absorption, ActiveEffect::new(0, 2400));
        app.update();
        assert_eq!(app.world().get::<Health>(target).unwrap().absorption(), 16.0);
    }

    #[test]
    fn fire_resistance_blocks_only_fire_damage() {
        let mut effects = Effects::default();
        effects.set(EffectKind::FireResistance, ActiveEffect::new(0, 100));
        assert_eq!(effects.reduce_damage(DamageSource::Fire, 10.0), 0.0);
        assert_eq!(effects.reduce_damage(DamageSource::Generic, 10.0), 10.0);
    }

    #[test]
    fn resistance_cuts_twenty_percent_per_level_except_for_the_void_and_kill() {
        let mut effects = Effects::default();
        assert_eq!(effects.reduce_damage(DamageSource::Generic, 10.0), 10.0);
        effects.set(EffectKind::Resistance, ActiveEffect::new(1, 100));
        assert!((effects.reduce_damage(DamageSource::Generic, 10.0) - 6.0).abs() < 1e-6);
        assert_eq!(effects.reduce_damage(DamageSource::Void, 10.0), 10.0);
        assert_eq!(effects.reduce_damage(DamageSource::Kill, 10.0), 10.0);
        effects.set(EffectKind::Resistance, ActiveEffect::new(4, 100));
        assert_eq!(effects.reduce_damage(DamageSource::Fall, 10.0), 0.0);
        effects.set(EffectKind::Resistance, ActiveEffect::new(9, 100));
        assert_eq!(effects.reduce_damage(DamageSource::Fall, 10.0), 0.0);
    }

    #[test]
    fn only_the_movement_effects_pause_movement_corrections() {
        let pausing: Vec<_> = EffectKind::ALL.into_iter().filter(|kind| kind.pauses_movement_corrections()).collect();
        assert_eq!(
            pausing,
            [
                EffectKind::Speed,
                EffectKind::Slowness,
                EffectKind::JumpBoost,
                EffectKind::Levitation,
                EffectKind::SlowFalling,
                EffectKind::Weaving
            ]
        );
    }

    #[test]
    fn movement_changes_are_flagged_only_for_speed_and_slowness() {
        let mut effects = Effects::default();
        effects.set(EffectKind::Haste, ActiveEffect::new(0, 100));
        assert!(!effects.take_movement_dirty());
        effects.set(EffectKind::Speed, ActiveEffect::new(0, 100));
        assert!(effects.take_movement_dirty());
        assert!(!effects.take_movement_dirty());
        effects.remove(EffectKind::Speed);
        assert!(effects.take_movement_dirty());
    }

    #[test]
    fn stored_effects_round_trip_and_drop_what_cannot_be_restored() {
        let mut effects = Effects::default();
        effects.set(
            EffectKind::Regeneration,
            ActiveEffect {
                amplifier: 2,
                remaining: 300,
                ambient: true,
                show_particles: false,
            },
        );
        effects.set(EffectKind::Speed, ActiveEffect::new(0, 50));
        let stored = effects.to_stored();

        let restored = Effects::restore(&stored);
        assert_eq!(restored.to_stored(), stored);
        assert_eq!(restored.get(EffectKind::Regeneration), effects.get(EffectKind::Regeneration));
        assert!(restored.has_pending() && restored.movement_dirty);

        let junk = [
            StoredEffect {
                id: 200,
                amplifier: 0,
                duration: 100,
                show_particles: true,
                ambient: false,
            },
            StoredEffect {
                id: EffectKind::InstantHealth.id(),
                amplifier: 0,
                duration: 100,
                show_particles: true,
                ambient: false,
            },
            StoredEffect {
                id: EffectKind::Speed.id(),
                amplifier: 0,
                duration: 0,
                show_particles: true,
                ambient: false,
            },
        ];
        assert!(Effects::restore(&junk).is_empty());
    }
}
