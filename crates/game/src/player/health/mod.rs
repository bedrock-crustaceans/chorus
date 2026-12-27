pub mod sync;

use crate::actor::query::{Actor, ActorView};
use crate::actor::storage::ActorIdentifier;
use crate::actor::ticking::Active;
use crate::actor::viewers::Despawn;
use crate::chat::BroadcastRequest;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::level::DimensionId;
use crate::level::dimension_type::DimensionType;
use crate::level::{Dimensions, Levels};
use crate::player::combat::{armor_of, reduce_for_armor, reduce_for_enchantments};
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::identity::PlayerIdentity;
use crate::player::spawn::{RespawnTarget, SpawnPoint, bed_area, bed_area_loaded, respawn_target};
use crate::player::{Player, PlayerFlags, TeleportOptions};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::{ActorStage, Actors, Finish};
use crate::server::ServerState;
use crate::world::chunks::loader::{ChunkLoader, ChunksLoaded, LoaderOf};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Added, ChildOf, Commands, Component, Entity, EntityCommands, EntityEvent, EntityWorldMut, Local, Query, Res, ResMut, Resource, With, Without, World};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

pub const PLAYER_MAX_HEALTH: f32 = 20.0;
pub const MAX_ABSORPTION: f32 = 16.0;
pub const VOID_DAMAGE: f32 = 4.0;
pub const VOID_DAMAGE_INTERVAL_TICKS: i64 = 10;
pub const HURT_TICKS: i64 = 10;
pub const DEATH_BODY_TICKS: u16 = 20;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HurtTime {
    until: i64,
    last: f32,
}

impl HurtTime {
    pub fn admit(&mut self, source: DamageSource, amount: f32, now: i64) -> Option<f32> {
        if source.ignores_hurt_time() {
            return Some(amount);
        }
        if now < self.until {
            let excess = amount - self.last;
            if excess <= 0.0 {
                return None;
            }
            self.last = amount;
            return Some(excess);
        }
        self.until = now + HURT_TICKS;
        self.last = amount;
        Some(amount)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(HurtTime)]
pub struct Health {
    current: f32,
    max: f32,
    base_max: f32,
    absorption: f32,
}

impl Default for Health {
    fn default() -> Self {
        Self::new(PLAYER_MAX_HEALTH)
    }
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeathTime(pub u16);

#[derive(Component, Default, Clone, Copy, Debug)]
#[require(DeathTime)]
pub struct Dead;

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerVanished {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DamageSource {
    Void,
    Fall,
    Starvation,
    Generic,
    Kill,
    Magic,
    Poison,
    Wither,
    Fire,
    Player(Entity),
    Mob(Entity),
    Projectile(Option<Entity>),
    IndirectMagic(Entity),
    Contact(Entity),
    Thorns(Entity),
    Fireworks(Entity),
    MaceSmash(Entity),
    Explosion(Option<Entity>),
}

pub mod cause {
    pub const OVERRIDE: u8 = 0;
    pub const CONTACT: u8 = 1;
    pub const ENTITY_ATTACK: u8 = 2;
    pub const PROJECTILE: u8 = 3;
    pub const FALL: u8 = 5;
    pub const FIRE_TICK: u8 = 7;
    pub const BLOCK_EXPLOSION: u8 = 10;
    pub const ENTITY_EXPLOSION: u8 = 11;
    pub const VOID: u8 = 12;
    pub const MAGIC: u8 = 14;
    pub const WITHER: u8 = 15;
    pub const STARVE: u8 = 16;
    pub const THORNS: u8 = 18;
    pub const FIREWORKS: u8 = 23;
    pub const MACE_SMASH: u8 = 34;
}

impl DamageSource {
    pub fn bypasses_invulnerability(self) -> bool {
        matches!(self, Self::Void | Self::Kill)
    }

    pub fn ignores_hurt_time(self) -> bool {
        matches!(self, Self::Kill)
    }

    pub fn reduced_by_armor(self) -> bool {
        matches!(self, Self::Player(_) | Self::Mob(_) | Self::Projectile(_) | Self::MaceSmash(_) | Self::Explosion(_))
    }

    pub fn attacker(self) -> Option<Entity> {
        match self {
            Self::Player(attacker)
            | Self::Mob(attacker)
            | Self::IndirectMagic(attacker)
            | Self::Projectile(Some(attacker))
            | Self::Contact(attacker)
            | Self::Thorns(attacker)
            | Self::Fireworks(attacker)
            | Self::MaceSmash(attacker)
            | Self::Explosion(Some(attacker)) => Some(attacker),
            _ => None,
        }
    }

    pub fn cause_id(self) -> u8 {
        match self {
            Self::Void => cause::VOID,
            Self::Fall => cause::FALL,
            Self::Starvation => cause::STARVE,
            Self::Generic | Self::Kill => cause::OVERRIDE,
            Self::Magic | Self::Poison | Self::IndirectMagic(_) => cause::MAGIC,
            Self::Wither => cause::WITHER,
            Self::Fire => cause::FIRE_TICK,
            Self::Player(_) | Self::Mob(_) => cause::ENTITY_ATTACK,
            Self::Projectile(_) => cause::PROJECTILE,
            Self::Contact(_) => cause::CONTACT,
            Self::Thorns(_) => cause::THORNS,
            Self::Fireworks(_) => cause::FIREWORKS,
            Self::MaceSmash(_) => cause::MACE_SMASH,
            Self::Explosion(Some(_)) => cause::ENTITY_EXPLOSION,
            Self::Explosion(None) => cause::BLOCK_EXPLOSION,
        }
    }

    pub fn is_melee(self) -> bool {
        self.cause_id() == cause::ENTITY_ATTACK
    }

    pub fn is_fire(self) -> bool {
        matches!(self, Self::Fire)
    }

    pub fn bypasses_resistance(self) -> bool {
        matches!(self, Self::Void | Self::Kill | Self::Starvation)
    }

    pub fn from_alias(alias: &str) -> Option<Self> {
        match alias.to_lowercase().as_str() {
            "generic" | "command" => Some(Self::Generic),
            "void" => Some(Self::Void),
            "fall" => Some(Self::Fall),
            "starve" | "starvation" => Some(Self::Starvation),
            "kill" => Some(Self::Kill),
            "magic" => Some(Self::Magic),
            "poison" => Some(Self::Poison),
            "wither" => Some(Self::Wither),
            "fire" => Some(Self::Fire),
            _ => None,
        }
    }

    pub fn death_message_key(self) -> &'static str {
        match self {
            Self::Void => "death.attack.outOfWorld",
            Self::Fall => "death.fell.accident.generic",
            Self::Starvation => "death.attack.starve",
            Self::Magic | Self::Poison => "death.attack.magic",
            Self::Wither => "death.attack.wither",
            Self::Fire => "death.attack.onFire",
            Self::Generic | Self::Kill => "death.attack.generic",
            Self::Player(_) => "death.attack.player",
            Self::Mob(_) => "death.attack.mob",
            Self::Projectile(Some(_)) => "death.attack.arrow",
            Self::Projectile(None) => "death.attack.generic",
            Self::IndirectMagic(_) => "death.attack.indirectMagic",
            Self::Contact(_) => "death.attack.generic",
            Self::Thorns(_) => "death.attack.thorns",
            Self::Fireworks(_) => "death.attack.fireworks",
            Self::MaceSmash(_) => "death.attack.mace_smash",
            Self::Explosion(Some(_)) => "death.attack.explosion.player",
            Self::Explosion(None) => "death.attack.explosion",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DamageOutcome {
    Ignored,
    Hurt { dealt: f32 },
    Killed { dealt: f32 },
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self {
            current: max,
            max,
            base_max: max,
            absorption: 0.0,
        }
    }

    pub fn set_max_bonus(&mut self, bonus: f32) {
        self.max = self.base_max + bonus.max(0.0);
        self.current = self.current.min(self.max);
    }

    pub fn absorption(&self) -> f32 {
        self.absorption
    }

    pub fn set_absorption(&mut self, absorption: f32) {
        self.absorption = absorption.clamp(0.0, MAX_ABSORPTION);
    }

    pub fn with_current(current: f32) -> Self {
        let mut health = Self::default();
        if current.is_finite() && current > 0.0 {
            health.current = current.min(health.max);
        }
        health
    }

    pub fn set_current(&mut self, current: f32) {
        if current.is_finite() && current > 0.0 {
            self.current = current.min(self.max);
        }
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn max(&self) -> f32 {
        self.max
    }

    pub fn is_dead(&self) -> bool {
        self.current <= 0.0
    }

    pub fn restore(&mut self) {
        self.current = self.max;
    }

    pub fn deplete(&mut self) {
        self.current = 0.0;
        self.absorption = 0.0;
    }

    pub fn heal(&mut self, amount: f32) -> bool {
        if self.is_dead() || !amount.is_finite() || amount <= 0.0 || self.current >= self.max {
            return false;
        }
        self.current = (self.current + amount).min(self.max);
        true
    }

    pub fn apply(&mut self, source: DamageSource, amount: f32, gamemode: Gamemode) -> DamageOutcome {
        if self.is_dead() || (gamemode.invulnerable() && !source.bypasses_invulnerability()) {
            return DamageOutcome::Ignored;
        }

        let (absorbed, dealt) = match source {
            DamageSource::Kill => (0.0, self.current),
            _ if amount.is_finite() && amount > 0.0 => {
                let absorbed = amount.min(self.absorption);
                (absorbed, (amount - absorbed).min(self.current))
            }
            _ => return DamageOutcome::Ignored,
        };

        self.absorption -= absorbed;
        self.current -= dealt;
        let dealt = absorbed + dealt;
        if self.is_dead() { DamageOutcome::Killed { dealt } } else { DamageOutcome::Hurt { dealt } }
    }
}

pub fn below_world(dimension: DimensionId, feet_y: f32) -> bool {
    DimensionType::from_id(dimension.0).is_some_and(|dimension| feet_y < f32::from(dimension.min_sub_chunk_y()) * 16.0)
}

pub fn void_damage_due(tick: i64) -> bool {
    tick % VOID_DAMAGE_INTERVAL_TICKS == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DamageId(pub u64);

#[derive(Resource, Default)]
pub struct DamageIds(u64);

impl DamageIds {
    pub fn allocate(&mut self) -> DamageId {
        self.0 += 1;
        DamageId(self.0)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DamageStage {
    Request,
    Resolve,
    Compute,
    Review,
    Apply,
    Done,
}

/// Single steps inside the damage stages that other plugins order around.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HealthSystems {
    /// Picks respawn points, in [`DamageStage::Apply`].
    RespawnPoints,
    /// Respawns players, in [`DamageStage::Apply`] after [`HealthSystems::RespawnPoints`].
    Respawn,
    /// Settles deaths (owed experience, drops, removal, vanishing, announcements), in [`DamageStage::Done`].
    Death,
    /// Vanishes dead players, inside [`HealthSystems::Death`].
    Vanish,
    /// Announces deaths, inside [`HealthSystems::Death`] after [`HealthSystems::Vanish`].
    Announce,
}

#[derive(Message, Clone, Debug)]
pub struct DamageRequest {
    pub id: DamageId,
    pub entity: Entity,
    pub amount: f32,
    pub source: DamageSource,
    pub critical: bool,
    pub piercing: bool,
    pub explosion: bool,
    pub push: Option<Vec3>,
    pub punch: f32,
    pub damager: Option<Entity>,
    pub armor_breach: f32,
}

impl DamageRequest {
    pub fn new(id: DamageId, entity: Entity, amount: f32, source: DamageSource) -> Self {
        Self {
            id,
            entity,
            amount,
            source,
            critical: false,
            piercing: false,
            explosion: false,
            push: None,
            punch: 0.0,
            damager: None,
            armor_breach: 0.0,
        }
    }

    pub fn explosion(mut self, explosion: bool) -> Self {
        self.explosion = explosion;
        self
    }

    pub fn cause_id(&self) -> u8 {
        match (self.source, self.explosion, self.damager) {
            (DamageSource::Explosion(_), ..) => self.source.cause_id(),
            (_, true, Some(_)) => cause::ENTITY_EXPLOSION,
            (_, true, None) => cause::BLOCK_EXPLOSION,
            _ => self.source.cause_id(),
        }
    }

    pub fn damaged_by(mut self, damager: Entity) -> Self {
        self.damager = Some(damager);
        self
    }

    pub fn breaching_armor(mut self, fraction: f32) -> Self {
        self.armor_breach = fraction;
        self
    }

    pub fn origin(&self) -> Option<Entity> {
        if self.explosion {
            self.damager.or(self.source.attacker())
        } else {
            self.source.attacker().or(self.damager)
        }
    }

    pub fn piercing(mut self, piercing: bool) -> Self {
        self.piercing = piercing;
        self
    }

    pub fn critical(mut self, critical: bool) -> Self {
        self.critical = critical;
        self
    }

    pub fn pushed_along(mut self, direction: Vec3) -> Self {
        self.push = Some(direction);
        self
    }

    pub fn punched(mut self, force: f32) -> Self {
        self.punch = force;
        self
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CancelDamage {
    pub id: DamageId,
}

#[derive(Message, Clone, Debug)]
pub struct DamageResolved {
    pub id: DamageId,
    pub entity: Entity,
    pub source: DamageSource,
    pub incoming: f32,
    pub reduced: f32,
    pub amount: f32,
    pub lethal: bool,
    pub critical: bool,
    pub push: Option<Vec3>,
    pub punch: f32,
}

#[derive(Message, Clone, Debug)]
pub struct DamageDealt {
    pub entity: Entity,
    pub incoming: f32,
    pub amount: f32,
    pub source: DamageSource,
    pub critical: bool,
    pub lethal: bool,
    pub push: Option<Vec3>,
    pub punch: f32,
}

impl DamageDealt {
    pub fn new(entity: Entity, amount: f32, source: DamageSource) -> Self {
        Self {
            entity,
            incoming: amount,
            amount,
            source,
            critical: false,
            lethal: false,
            push: None,
            punch: 0.0,
        }
    }
}

/// A hit about to kill its target, triggered before [`ActorDying`]. An observer that saves the target
/// sets its health and calls [`LethalHit::survive`].
#[derive(EntityEvent, Clone, Debug)]
pub struct LethalHit {
    #[event_target]
    pub entity: Entity,
    pub source: DamageSource,
    survived: bool,
}

impl LethalHit {
    pub fn new(entity: Entity, source: DamageSource) -> Self {
        Self { entity, source, survived: false }
    }

    pub fn survive(&mut self) {
        self.survived = true;
    }

    pub fn is_survived(&self) -> bool {
        self.survived
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct ActorDying {
    #[event_target]
    pub entity: Entity,
    pub source: DamageSource,
    pub killer: Option<Entity>,
    pub incoming: f32,
    pub amount: f32,
    pub critical: bool,
    pub push: Option<Vec3>,
    pub cancelled: bool,
}

impl ActorDying {
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

pub fn kill(world: &mut World, dying: &ActorDying) {
    let Ok(mut entity) = world.get_entity_mut(dying.entity) else {
        return;
    };
    if entity.contains::<Dead>() {
        return;
    }
    let Some(mut health) = entity.get_mut::<Health>() else {
        return;
    };
    health.deplete();
    let name = entity.get::<PlayerIdentity>().map(|identity| identity.name().to_string());
    entity.insert(Dead);
    world.write_message(DamageDealt {
        entity: dying.entity,
        incoming: dying.incoming,
        amount: dying.amount,
        source: dying.source,
        critical: dying.critical,
        lethal: true,
        push: dying.push,
        punch: 0.0,
    });
    if let Some(name) = name {
        world.write_message(PlayerDied {
            entity: dying.entity,
            name,
            source: dying.source,
        });
    }
}

#[derive(Message, Clone, Debug)]
pub struct PlayerDied {
    pub entity: Entity,
    pub name: String,
    pub source: DamageSource,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RespawnRequest {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RespawnPointRequest {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RespawnPointFound {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub feet: Vec3,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RespawnSearch;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ResolvedRespawn(pub RespawnTarget);

#[derive(Message, Clone, Copy, Debug)]
pub struct HealthChanged {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerRespawned {
    pub entity: Entity,
    pub bed_missing: bool,
}

#[derive(Message, Clone, Debug)]
pub struct DeathAnnounced {
    pub entity: Entity,
    pub key: &'static str,
    pub names: Vec<String>,
}

pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, Health>();
        app.init_resource::<DamageIds>()
            .add_message::<DamageRequest>()
            .add_message::<CancelDamage>()
            .add_message::<DamageResolved>()
            .add_message::<DamageDealt>()
            .add_message::<PlayerDied>()
            .add_message::<RespawnRequest>()
            .add_message::<RespawnPointRequest>()
            .add_message::<RespawnPointFound>()
            .add_message::<HealthChanged>()
            .add_message::<PlayerRespawned>()
            .add_message::<DeathAnnounced>()
            .add_message::<PlayerVanished>()
            .add_message::<crate::player::spawn::SpawnPointChanged>()
            .configure_sets(
                Actors,
                (
                    DamageStage::Request,
                    DamageStage::Resolve,
                    DamageStage::Compute,
                    DamageStage::Review,
                    DamageStage::Apply,
                    DamageStage::Done,
                )
                    .chain()
                    .in_set(ActorStage::Tick),
            )
            .add_systems(
                Actors,
                (
                    void_damage.in_set(DamageStage::Request),
                    tick_death_time.in_set(DamageStage::Request),
                    resolve_damage.in_set(DamageStage::Compute),
                    review_damage.run_if(bevy_ecs::schedule::common_conditions::on_message::<DamageResolved>).in_set(DamageStage::Review),
                    (
                        apply_damage,
                        (find_respawn_points, resolve_respawn_searches).chain().in_set(HealthSystems::RespawnPoints),
                        handle_respawn.in_set(HealthSystems::Respawn),
                    )
                        .chain()
                        .in_set(DamageStage::Apply),
                    (
                        crate::actor::orb::mark_experience_owed,
                        crate::actor::item::spawn_mob_drops,
                        crate::actor::orb::spawn_death_experience,
                        remove_dead_mobs,
                        vanish_dead_players.in_set(HealthSystems::Vanish),
                        announce_death.in_set(HealthSystems::Announce),
                    )
                        .chain()
                        .in_set(HealthSystems::Death)
                        .in_set(DamageStage::Done),
                ),
            )
            .add_systems(
                Actors,
                (
                    sync::send_damage_events.in_set(DamageStage::Done).before(HealthSystems::Death),
                    sync::send_health_changes.in_set(DamageStage::Resolve),
                    sync::send_player_vanishes.in_set(DamageStage::Done).after(HealthSystems::Vanish),
                    sync::send_respawns.in_set(DamageStage::Apply).after(HealthSystems::Respawn),
                    sync::send_respawn_points.in_set(DamageStage::Apply).after(HealthSystems::RespawnPoints),
                    sync::send_death_info.in_set(DamageStage::Done).after(HealthSystems::Announce),
                ),
            )
            .add_systems(Finish, sync::send_spawn_point_changes);
    }
}

type VoidTarget = (Entity, ActorView, &'static DimensionId, &'static Gamemode);
type Respawning = (
    &'static mut Health,
    Actor,
    &'static mut DimensionId,
    Option<&'static SpawnPoint>,
    Option<&'static ResolvedRespawn>,
    Option<&'static mut PlayerFlags>,
);
type Assessed = (
    &'static Health,
    &'static HurtTime,
    Option<&'static Gamemode>,
    Option<&'static Effects>,
    Option<&'static PlayerInventory>,
);
type Victim = (&'static mut Health, &'static mut HurtTime, Option<&'static Gamemode>);
type DeadMob = (With<Dead>, Without<Player>, Without<Despawn>);

pub fn void_damage(state: Res<ServerState>, players: Query<VoidTarget, (With<Player>, Without<Dead>)>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>) {
    if !void_damage_due(state.tick()) {
        return;
    }

    for (entity, actor, dimension, gamemode) in &players {
        if *gamemode == Gamemode::Spectator || !below_world(*dimension, actor.feet().y) {
            continue;
        }
        requests.write(DamageRequest::new(ids.allocate(), entity, VOID_DAMAGE, DamageSource::Void));
    }
}

pub fn reduced_damage(request: &DamageRequest, items: &ItemRegistry, effects: Option<&Effects>, inventory: Option<&PlayerInventory>) -> f32 {
    let mut amount = request.amount;
    if let Some(inventory) = inventory {
        if request.source.reduced_by_armor() {
            let (points, toughness) = armor_of(inventory, items);
            amount = reduce_for_armor(amount, points, toughness, request.armor_breach);
        }
        amount = reduce_for_enchantments(amount, inventory.armor().slots(), request.source);
    }
    effects.map_or(amount, |effects| effects.reduce_damage(request.source, amount))
}

fn only_pushes(incoming: f32, push: Option<Vec3>) -> bool {
    incoming == 0.0 && push.is_some()
}

fn harmable(health: &Health, gamemode: Gamemode, source: DamageSource, amount: f32, only_pushes: bool) -> bool {
    let usable = source.ignores_hurt_time() || only_pushes || (amount.is_finite() && amount > 0.0);
    !health.is_dead() && (!gamemode.invulnerable() || source.bypasses_invulnerability()) && usable
}

#[derive(SystemParam)]
pub struct ResolveDamageParams<'w, 's> {
    state: Res<'w, ServerState>,
    items: Res<'w, ItemRegistry>,
    vetoes: MessageReader<'w, 's, CancelDamage>,
    requests: MessageReader<'w, 's, DamageRequest>,
    victims: Query<'w, 's, Assessed, Without<Dead>>,
    resolved: MessageWriter<'w, DamageResolved>,
    projected: Local<'s, HashMap<Entity, (Health, HurtTime)>>,
}

pub fn resolve_damage(params: ResolveDamageParams) {
    let ResolveDamageParams {
        state,
        items,
        mut vetoes,
        mut requests,
        victims,
        mut resolved,
        mut projected,
    } = params;
    projected.clear();
    let vetoed: HashSet<DamageId> = vetoes.read().map(|veto| veto.id).collect();
    let mut admitted: Vec<(&DamageRequest, f32)> = requests
        .read()
        .filter(|request| !vetoed.contains(&request.id))
        .filter_map(|request| {
            let (_, _, _, effects, inventory) = victims.get(request.entity).ok()?;
            Some((request, reduced_damage(request, &items, effects, inventory)))
        })
        .collect();
    admitted.sort_by(|(a, a_reduced), (b, b_reduced)| a.entity.cmp(&b.entity).then(b_reduced.total_cmp(a_reduced)).then(a.source.cmp(&b.source)));
    for (request, reduced) in admitted {
        let Ok((health, hurt, gamemode, ..)) = victims.get(request.entity) else {
            continue;
        };
        let gamemode = gamemode.copied().unwrap_or_default();
        let (health, hurt) = projected.entry(request.entity).or_insert((*health, *hurt));
        if !harmable(health, gamemode, request.source, reduced, only_pushes(request.amount, request.push)) {
            continue;
        }
        let Some(amount) = hurt.admit(request.source, reduced, state.tick()) else {
            continue;
        };
        let lethal = matches!(health.apply(request.source, amount, gamemode), DamageOutcome::Killed { .. });
        resolved.write(DamageResolved {
            id: request.id,
            entity: request.entity,
            source: request.source,
            incoming: request.amount,
            reduced,
            amount,
            lethal,
            critical: request.critical,
            push: request.push,
            punch: request.punch,
        });
    }
}

#[derive(SystemParam)]
pub struct ApplyDamageParams<'w, 's> {
    state: Res<'w, ServerState>,
    vetoes: MessageReader<'w, 's, CancelDamage>,
    resolved: MessageReader<'w, 's, DamageResolved>,
    victims: Query<'w, 's, Victim, Without<Dead>>,
    commands: Commands<'w, 's>,
    dealt: MessageWriter<'w, DamageDealt>,
    dying: Local<'s, HashSet<Entity>>,
}

pub fn apply_damage(params: ApplyDamageParams) {
    let ApplyDamageParams {
        state,
        mut vetoes,
        mut resolved,
        mut victims,
        mut commands,
        mut dealt,
        mut dying,
    } = params;
    dying.clear();
    let vetoed: HashSet<DamageId> = vetoes.read().map(|veto| veto.id).collect();

    for hit in resolved.read() {
        if vetoed.contains(&hit.id) {
            continue;
        }
        let Ok((mut health, mut hurt, gamemode)) = victims.get_mut(hit.entity) else {
            continue;
        };
        if dying.contains(&hit.entity) {
            continue;
        }
        let gamemode = gamemode.copied().unwrap_or_default();
        let only_pushes = only_pushes(hit.incoming, hit.push);
        if !harmable(&health, gamemode, hit.source, hit.reduced, only_pushes) {
            continue;
        }
        let Some(amount) = hurt.admit(hit.source, hit.reduced, state.tick()) else {
            continue;
        };
        let message = |amount: f32, lethal: bool| DamageDealt {
            entity: hit.entity,
            incoming: hit.incoming,
            amount,
            source: hit.source,
            critical: hit.critical,
            lethal,
            push: hit.push,
            punch: hit.punch,
        };

        let mut projected = *health;
        match projected.apply(hit.source, amount, gamemode) {
            DamageOutcome::Ignored if only_pushes => {
                dealt.write(message(0.0, false));
            }
            DamageOutcome::Ignored => {}
            DamageOutcome::Hurt { dealt: amount } => {
                *health = projected;
                dealt.write(message(amount, false));
            }
            DamageOutcome::Killed { dealt: amount } => {
                dying.insert(hit.entity);
                let event = ActorDying {
                    entity: hit.entity,
                    source: hit.source,
                    killer: hit.source.attacker(),
                    incoming: hit.incoming,
                    amount,
                    critical: hit.critical,
                    push: hit.push,
                    cancelled: false,
                };
                let survived = message(amount, false);
                commands.queue(move |world: &mut World| {
                    let mut dying = event;
                    let mut lethal = LethalHit::new(dying.entity, dying.source);
                    world.trigger_ref(&mut lethal);
                    if lethal.is_survived() {
                        world.write_message(survived);
                        return;
                    }
                    world.trigger_ref(&mut dying);
                    if !dying.cancelled {
                        kill(world, &dying);
                    }
                });
            }
        }
    }
}

#[derive(SystemParam)]
pub struct RespawnPointParams<'w, 's> {
    levels: Levels<'w, 's>,
    dimensions: Dimensions<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    found: MessageWriter<'w, RespawnPointFound>,
    commands: Commands<'w, 's>,
}

impl RespawnPointParams<'_, '_> {
    fn answer(&mut self, entity: Entity, spawn: Option<&SpawnPoint>) {
        let target = respawn_target(spawn, self.levels.default(), &self.dimensions, &self.registry);
        self.commands.entity(entity).insert(ResolvedRespawn(target));
        self.found.write(RespawnPointFound {
            entity,
            dimension: target.dimension,
            feet: target.feet,
        });
    }
}

pub fn find_respawn_points(
    mut requests: MessageReader<RespawnPointRequest>,
    players: Query<(Option<&SpawnPoint>, Option<&ResolvedRespawn>), (With<Player>, With<Dead>)>,
    searches: Query<&ChildOf, With<RespawnSearch>>,
    mut params: RespawnPointParams,
    mut searching: Local<HashSet<Entity>>,
) {
    searching.clear();
    searching.extend(searches.iter().map(ChildOf::parent));
    for request in requests.read() {
        let Ok((spawn, resolved)) = players.get(request.entity) else {
            continue;
        };
        if let Some(ResolvedRespawn(target)) = resolved {
            params.found.write(RespawnPointFound {
                entity: request.entity,
                dimension: target.dimension,
                feet: target.feet,
            });
            continue;
        }
        if bed_area_loaded(spawn, &params.dimensions) {
            params.answer(request.entity, spawn);
            continue;
        }
        let Some((dimension, area)) = bed_area(spawn, &params.dimensions) else { continue };
        let Some(dimension) = params.dimensions.entity(dimension) else { continue };
        if searching.insert(request.entity) {
            params.commands.spawn((ChunkLoader(area), LoaderOf(dimension), RespawnSearch, ChildOf(request.entity)));
        }
    }
}

pub fn resolve_respawn_searches(
    searches: Query<&ChildOf, (With<RespawnSearch>, Added<ChunksLoaded>)>,
    players: Query<Option<&SpawnPoint>, (With<Player>, With<Dead>, Without<ResolvedRespawn>)>,
    mut params: RespawnPointParams,
) {
    for search in &searches {
        if let Ok(spawn) = players.get(search.parent()) {
            params.answer(search.parent(), spawn);
        }
    }
}

pub fn handle_respawn(
    mut requests: MessageReader<RespawnRequest>,
    mut players: Query<Respawning, With<Dead>>,
    searches: Query<(Entity, &ChildOf), With<RespawnSearch>>,
    levels: Levels,
    dimensions: Dimensions,
    registry: Res<BlockRegistry>,
    mut respawned: MessageWriter<PlayerRespawned>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let Ok((mut health, mut actor, mut dimension, spawn, resolved, flags)) = players.get_mut(request.entity) else {
            continue;
        };
        let target = match resolved {
            Some(ResolvedRespawn(target)) => *target,
            None if bed_area_loaded(spawn, &dimensions) => respawn_target(spawn, levels.default(), &dimensions, &registry),
            None => continue,
        };

        health.restore();
        commands.entity(request.entity).remove::<(Dead, DeathTime, ResolvedRespawn)>();
        for (search, _) in searches.iter().filter(|(_, parent)| parent.parent() == request.entity) {
            commands.entity(search).despawn();
        }
        if let Some(mut flags) = flags {
            flags.invisible = false;
        }

        *dimension = target.dimension;
        actor.teleport(target.feet, TeleportOptions::default());
        if target.bed_missing {
            commands.entity(request.entity).remove::<SpawnPoint>();
        }
        respawned.write(PlayerRespawned {
            entity: request.entity,
            bed_missing: target.bed_missing,
        });
    }
}

pub fn tick_death_time(mut dead: Query<&mut DeathTime, (With<Dead>, With<Active>)>) {
    for mut time in &mut dead {
        time.0 = time.0.saturating_add(1);
    }
}

pub fn body_expired(time: DeathTime) -> bool {
    time.0 > DEATH_BODY_TICKS
}

pub fn remove_dead_mobs(dead: Query<(Entity, &DeathTime), DeadMob>, mut commands: Commands) {
    for (entity, time) in &dead {
        if body_expired(*time) {
            commands.entity(entity).insert(Despawn);
        }
    }
}

pub fn vanish_dead_players(mut dead: Query<(Entity, &DeathTime, &Transform, &DimensionId, &mut PlayerFlags), (With<Dead>, With<Player>)>, mut vanished: MessageWriter<PlayerVanished>) {
    for (entity, time, transform, dimension, mut flags) in &mut dead {
        if !body_expired(*time) || flags.invisible {
            continue;
        }
        flags.invisible = true;
        vanished.write(PlayerVanished {
            entity,
            dimension: *dimension,
            position: transform.position,
        });
    }
}

fn mob_name(identifier: &str) -> String {
    format!("%entity.{}.name", crate::protocol::identifiers::without_default_namespace(identifier))
}

pub fn announce_death(
    mut reader: MessageReader<PlayerDied>,
    identities: Query<&PlayerIdentity>,
    kinds: Query<&ActorIdentifier>,
    mut broadcast: MessageWriter<BroadcastRequest>,
    mut announced: MessageWriter<DeathAnnounced>,
) {
    for death in reader.read() {
        let mut names = vec![death.name.clone()];
        let mut source = death.source;
        if let Some(attacker) = source.attacker() {
            let name = identities
                .get(attacker)
                .map(|identity| identity.name().to_string())
                .ok()
                .or_else(|| kinds.get(attacker).ok().map(|kind| mob_name(kind.0)));
            match name {
                Some(name) => names.push(name),
                None if matches!(source, DamageSource::Explosion(_)) => source = DamageSource::Explosion(None),
                None => {}
            }
        }
        announced.write(DeathAnnounced {
            entity: death.entity,
            key: source.death_message_key(),
            names: names.clone(),
        });

        broadcast.write(BroadcastRequest::translate(format!("%{}", source.death_message_key()), names));
    }
}

pub trait HealthCommandsExt {
    fn heal_full(&mut self) -> &mut Self;
    fn heal(&mut self, amount: f32) -> &mut Self;
}

fn change_health(entity: EntityWorldMut, change: impl FnOnce(&mut Health) -> bool) {
    let id = entity.id();
    let world = entity.into_world_mut();
    let Some(mut health) = world.get_mut::<Health>(id) else {
        return;
    };
    if change(&mut health) {
        world.write_message(HealthChanged { entity: id });
    }
}

impl HealthCommandsExt for EntityCommands<'_> {
    fn heal_full(&mut self) -> &mut Self {
        self.queue(|entity: EntityWorldMut| {
            change_health(entity, |health| {
                health.restore();
                health.set_absorption(0.0);
                true
            })
        })
    }

    fn heal(&mut self, amount: f32) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| change_health(entity, |health| health.heal(amount)))
    }
}

impl crate::request::Request for DamageRequest {
    type Cancel = CancelDamage;

    fn cancel(&self, _: Option<String>) -> CancelDamage {
        CancelDamage { id: self.id }
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct DamageAttempt {
    #[event_target]
    pub entity: Entity,
    pub id: DamageId,
    pub source: DamageSource,
    pub incoming: f32,
    pub amount: f32,
    pub lethal: bool,
    pub critical: bool,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(DamageAttempt);

pub fn review_damage(world: &mut World, mut cursor: Local<bevy_ecs::message::MessageCursor<DamageResolved>>) {
    let hits: Vec<DamageResolved> = cursor.read(world.resource::<bevy_ecs::message::Messages<DamageResolved>>()).cloned().collect();
    for hit in hits {
        let mut attempt = DamageAttempt {
            entity: hit.entity,
            id: hit.id,
            source: hit.source,
            incoming: hit.incoming,
            amount: hit.amount,
            lethal: hit.lethal,
            critical: hit.critical,
            cancelled: None,
        };
        world.trigger_ref(&mut attempt);
        if attempt.is_cancelled() {
            world.write_message(CancelDamage { id: hit.id });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{DefaultLevel, Dimensions, Level, Levels};
    use crate::player::PendingTeleport;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::On;
    use bevy_ecs::system::RunSystemOnce;

    fn veto_generic(mut requests: MessageReader<DamageRequest>, mut cancel: MessageWriter<CancelDamage>) {
        for request in requests.read().filter(|request| request.source == DamageSource::Generic) {
            cancel.write(CancelDamage { id: request.id });
        }
    }

    fn spawn_player(app: &mut App, gamemode: Gamemode) -> Entity {
        app.world_mut().spawn((Health::default(), gamemode, PlayerIdentity::new("Steve".to_string(), String::new(), None))).id()
    }

    fn request(app: &mut App, entity: Entity, amount: f32, source: DamageSource) {
        let id = app.world_mut().resource_mut::<DamageIds>().allocate();
        app.world_mut().write_message(DamageRequest::new(id, entity, amount, source));
    }

    fn bed_world(app: &mut App) -> (Entity, Entity, DimensionId) {
        use crate::level::dimension_type::DimensionType;
        use crate::level::{Dimension, InLevel};
        use crate::worldgen::void::VoidGenerator;
        app.add_message::<BroadcastRequest>();
        let level = app.world().resource::<DefaultLevel>().0;
        let dimension = Dimension::new(
            DimensionType::Overworld,
            VoidGenerator {
                biome: 1,
                air_id: 0,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let id = dimension.id();
        let dimension = app.world_mut().spawn((dimension, InLevel(level))).id();
        let player = spawn_player(app, Gamemode::Survival);
        app.world_mut().entity_mut(player).insert((
            Player,
            PlayerFlags::default(),
            Transform::at(Vec3::new(0.0, 80.0, 0.0)),
            id,
            PendingTeleport::default(),
            SpawnPoint {
                dimension: id,
                position: BED,
                forced: false,
            },
        ));
        request(app, player, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        app.world_mut().resource_mut::<Messages<RespawnPointFound>>().clear();
        (dimension, player, id)
    }

    const BED: glam::IVec3 = glam::IVec3::new(5000, 64, 5000);

    fn search_of(app: &mut App, player: Entity) -> Option<Entity> {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &ChildOf), With<RespawnSearch>>()
            .iter(world)
            .find(|(_, parent)| parent.parent() == player)
            .map(|(search, _)| search)
    }

    fn load_bed_area(app: &mut App, id: DimensionId) {
        let mut dimension = crate::level::levels::dimension_mut(app.world_mut(), id).unwrap();
        for x in (BED.x >> 4) - 1..=(BED.x >> 4) + 1 {
            for z in (BED.z >> 4) - 1..=(BED.z >> 4) + 1 {
                dimension.insert_chunk(x, z, std::sync::Arc::new(crate::level::chunk::Chunk::new(x, z, -4, 24, 0, 1)));
            }
        }
    }

    #[test]
    fn a_bed_in_an_unloaded_chunk_holds_the_respawn_until_its_chunks_are_loaded() {
        let mut app = test_app();
        let (_, player, id) = bed_world(&mut app);

        app.world_mut().write_message(RespawnPointRequest { entity: player });
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().resource::<Messages<RespawnPointFound>>().len(), 0);
        let search = search_of(&mut app, player).expect("a respawn search holds the bed chunks");
        assert_eq!(app.world().get::<ChunkLoader>(search).unwrap().0.chunks().count(), 9);

        app.world_mut().write_message(RespawnRequest { entity: player });
        app.world_mut().write_message(RespawnPointRequest { entity: player });
        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<Dead>(player).is_some());
        assert!(app.world().get::<SpawnPoint>(player).is_some());
        assert_eq!(search_of(&mut app, player), Some(search));

        load_bed_area(&mut app, id);
        app.world_mut().entity_mut(search).insert(ChunksLoaded);
        app.world_mut().run_schedule(Actors);
        let found: Vec<RespawnPointFound> = app.world_mut().resource_mut::<Messages<RespawnPointFound>>().drain().collect();
        assert_eq!(found.len(), 1);
        assert!(app.world().get::<ResolvedRespawn>(player).unwrap().0.bed_missing);

        app.world_mut().write_message(RespawnRequest { entity: player });
        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<Dead>(player).is_none());
        assert!(app.world().get::<SpawnPoint>(player).is_none());
        assert!(app.world().get_entity(search).is_err());
    }

    #[test]
    fn a_player_leaving_while_waiting_for_a_bed_releases_its_chunks() {
        let mut app = test_app();
        let (_, player, id) = bed_world(&mut app);
        app.world_mut().write_message(RespawnPointRequest { entity: player });
        app.world_mut().run_schedule(Actors);
        let search = search_of(&mut app, player).unwrap();
        load_bed_area(&mut app, id);

        let unload = app.world_mut().register_system(crate::world::chunks::unload_distant_chunks);
        let unload_pass = |app: &mut App| {
            for _ in 0..crate::world::chunks::UNLOAD_INTERVAL_TICKS {
                app.world_mut().run_system(unload).unwrap();
            }
        };
        let bed_chunk_loaded = |app: &App| crate::level::levels::dimension(app.world(), id).unwrap().get_chunk(BED.x >> 4, BED.z >> 4).is_some();
        unload_pass(&mut app);
        assert!(bed_chunk_loaded(&app));

        app.world_mut().despawn(player);
        assert!(app.world().get_entity(search).is_err());
        unload_pass(&mut app);
        assert!(!bed_chunk_loaded(&app));
    }

    fn test_app() -> App {
        let mut app = App::new();
        let level = app.world_mut().spawn(Level::in_memory("test", 0)).id();
        app.world_mut().insert_resource(DefaultLevel(level));
        app.insert_resource(ServerState::new())
            .insert_resource(BlockRegistry::new())
            .insert_resource(ItemRegistry::default())
            .add_plugins(HealthPlugin);
        app
    }

    #[test]
    fn a_second_hit_in_the_hurt_window_deals_only_the_excess() {
        let mut hurt = HurtTime::default();
        assert_eq!(hurt.admit(DamageSource::Generic, 4.0, 100), Some(4.0));
        assert_eq!(hurt.admit(DamageSource::Generic, 3.0, 105), None);
        assert_eq!(hurt.admit(DamageSource::Generic, 6.0, 106), Some(2.0));
        assert_eq!(hurt.admit(DamageSource::Generic, 6.0, 109), None);
        assert_eq!(hurt.admit(DamageSource::Generic, 1.0, 110), Some(1.0));
        assert_eq!(hurt.admit(DamageSource::Kill, 0.0, 111), Some(0.0));
    }

    #[test]
    fn survival_takes_damage_and_dies_at_zero() {
        let mut health = Health::default();
        assert_eq!(health.apply(DamageSource::Generic, 6.0, Gamemode::Survival), DamageOutcome::Hurt { dealt: 6.0 });
        assert_eq!(health.current(), 14.0);
        assert_eq!(health.apply(DamageSource::Generic, 100.0, Gamemode::Survival), DamageOutcome::Killed { dealt: 14.0 });
        assert!(health.is_dead());
        assert_eq!(health.apply(DamageSource::Generic, 1.0, Gamemode::Survival), DamageOutcome::Ignored);
    }

    #[test]
    fn absorption_takes_damage_before_health_and_boost_raises_the_maximum() {
        let mut health = Health::default();
        health.set_absorption(4.0);
        assert_eq!(health.apply(DamageSource::Generic, 3.0, Gamemode::Survival), DamageOutcome::Hurt { dealt: 3.0 });
        assert_eq!((health.absorption(), health.current()), (1.0, PLAYER_MAX_HEALTH));
        assert_eq!(health.apply(DamageSource::Generic, 3.0, Gamemode::Survival), DamageOutcome::Hurt { dealt: 3.0 });
        assert_eq!((health.absorption(), health.current()), (0.0, PLAYER_MAX_HEALTH - 2.0));

        health.set_max_bonus(8.0);
        assert_eq!(health.max(), PLAYER_MAX_HEALTH + 8.0);
        health.restore();
        assert_eq!(health.current(), PLAYER_MAX_HEALTH + 8.0);
        health.set_max_bonus(0.0);
        assert_eq!((health.max(), health.current()), (PLAYER_MAX_HEALTH, PLAYER_MAX_HEALTH));
    }

    #[test]
    fn creative_and_spectator_ignore_damage_except_void_and_kill() {
        for gamemode in [Gamemode::Creative, Gamemode::Spectator] {
            let mut health = Health::default();
            assert_eq!(health.apply(DamageSource::Generic, 5.0, gamemode), DamageOutcome::Ignored);
            assert_eq!(health.apply(DamageSource::Fall, 5.0, gamemode), DamageOutcome::Ignored);
            assert_eq!(health.current(), PLAYER_MAX_HEALTH);
            assert_eq!(health.apply(DamageSource::Void, 4.0, gamemode), DamageOutcome::Hurt { dealt: 4.0 });
            assert_eq!(health.apply(DamageSource::Kill, 0.0, gamemode), DamageOutcome::Killed { dealt: 16.0 });
        }
    }

    #[test]
    fn healing_caps_at_max_and_skips_the_dead() {
        let mut health = Health::default();
        assert!(!health.heal(1.0));
        health.apply(DamageSource::Generic, 5.0, Gamemode::Survival);
        assert!(health.heal(2.0));
        assert_eq!(health.current(), 17.0);
        assert!(health.heal(10.0));
        assert_eq!(health.current(), PLAYER_MAX_HEALTH);
        health.apply(DamageSource::Kill, 0.0, Gamemode::Survival);
        assert!(!health.heal(1.0));
    }

    #[test]
    fn invalid_amounts_are_ignored() {
        let mut health = Health::default();
        for amount in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            assert_eq!(health.apply(DamageSource::Generic, amount, Gamemode::Survival), DamageOutcome::Ignored);
        }
        assert_eq!(health.current(), PLAYER_MAX_HEALTH);
    }

    #[test]
    fn stored_health_is_clamped_and_never_restores_a_corpse() {
        assert_eq!(Health::with_current(7.5).current(), 7.5);
        assert_eq!(Health::with_current(99.0).current(), PLAYER_MAX_HEALTH);
        for stored in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            assert_eq!(Health::with_current(stored), Health::default());
        }
    }

    #[test]
    fn restore_refills_health() {
        let mut health = Health::default();
        health.apply(DamageSource::Kill, 0.0, Gamemode::Survival);
        health.restore();
        assert_eq!(health.current(), PLAYER_MAX_HEALTH);
    }

    #[test]
    fn void_starts_below_the_dimension_minimum() {
        assert!(below_world(DimensionId(0), -64.1));
        assert!(!below_world(DimensionId(0), -64.0));
        assert!(below_world(DimensionId(1), -0.1));
        assert!(!below_world(DimensionId(1), 0.0));
        assert!(!below_world(DimensionId(99), -1000.0));
        assert!(void_damage_due(0) && void_damage_due(20) && !void_damage_due(5));
    }

    #[test]
    fn plugins_can_veto_damage_in_the_resolve_set() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>().add_systems(Actors, veto_generic.in_set(DamageStage::Resolve));
        let vetoed = spawn_player(&mut app, Gamemode::Survival);
        let hurt = spawn_player(&mut app, Gamemode::Survival);
        let doomed = spawn_player(&mut app, Gamemode::Survival);

        request(&mut app, vetoed, 5.0, DamageSource::Generic);
        request(&mut app, hurt, 5.0, DamageSource::Fall);
        request(&mut app, doomed, 0.0, DamageSource::Kill);
        app.world_mut().run_schedule(Actors);

        assert_eq!(app.world().get::<Health>(vetoed).unwrap().current(), PLAYER_MAX_HEALTH);
        assert_eq!(app.world().get::<Health>(hurt).unwrap().current(), 15.0);
        assert!(app.world().get::<Dead>(doomed).is_some());
        assert!(app.world().get::<Dead>(hurt).is_none());
        assert_eq!(app.world().resource::<Messages<DamageDealt>>().len(), 2);
        assert_eq!(app.world().resource::<Messages<PlayerDied>>().len(), 1);
        assert_eq!(app.world().resource::<Messages<BroadcastRequest>>().len(), 1);
    }

    fn veto_reviewed_lethal(mut resolved: MessageReader<DamageResolved>, mut cancel: MessageWriter<CancelDamage>) {
        for hit in resolved.read().filter(|hit| hit.lethal) {
            cancel.write(CancelDamage { id: hit.id });
        }
    }

    #[test]
    fn a_harmless_hit_that_pushes_is_dealt_without_costing_health() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let pushed = spawn_player(&mut app, Gamemode::Survival);
        let creative = spawn_player(&mut app, Gamemode::Creative);
        let untouched = spawn_player(&mut app, Gamemode::Survival);
        for player in [pushed, creative] {
            let id = app.world_mut().resource_mut::<DamageIds>().allocate();
            app.world_mut().write_message(DamageRequest::new(id, player, 0.0, DamageSource::Projectile(None)).pushed_along(Vec3::X));
        }
        request(&mut app, untouched, 0.0, DamageSource::Projectile(None));
        app.world_mut().run_schedule(Actors);

        let dealt: Vec<_> = app.world_mut().resource_mut::<Messages<DamageDealt>>().drain().collect();
        assert_eq!(dealt.len(), 1);
        assert_eq!((dealt[0].entity, dealt[0].amount, dealt[0].push), (pushed, 0.0, Some(Vec3::X)));
        assert_eq!(app.world().get::<Health>(pushed).unwrap().current(), PLAYER_MAX_HEALTH);
    }

    #[test]
    fn resolved_damage_reports_the_final_amount_and_whether_it_kills() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 6.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        let resolved: Vec<_> = app.world_mut().resource_mut::<Messages<DamageResolved>>().drain().collect();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].amount, 6.0);
        assert!(!resolved[0].lethal);

        request(&mut app, player, 100.0, DamageSource::Kill);
        app.world_mut().run_schedule(Actors);
        let resolved: Vec<_> = app.world_mut().resource_mut::<Messages<DamageResolved>>().drain().collect();
        assert!(resolved[0].lethal);
    }

    #[test]
    fn same_tick_hits_resolve_the_same_whatever_order_they_were_requested_in() {
        let resolve = |hits: &[(f32, DamageSource)]| {
            let mut app = test_app();
            app.add_message::<BroadcastRequest>();
            let player = spawn_player(&mut app, Gamemode::Survival);
            for &(amount, source) in hits {
                request(&mut app, player, amount, source);
            }
            app.world_mut().run_schedule(Actors);
            let resolved: Vec<(f32, DamageSource)> = app.world_mut().resource_mut::<Messages<DamageResolved>>().drain().map(|hit| (hit.amount, hit.source)).collect();
            resolved
        };
        let hits = [(3.0, DamageSource::Fall), (7.0, DamageSource::Generic), (7.0, DamageSource::Magic)];
        let forward = resolve(&hits);
        let reversed = resolve(&[hits[2], hits[1], hits[0]]);
        assert_eq!(forward, reversed);
        assert_eq!(forward, vec![(7.0, DamageSource::Generic)]);
    }

    #[test]
    fn plugins_can_cancel_a_resolved_lethal_hit_in_the_review_set() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>().add_systems(Actors, veto_reviewed_lethal.in_set(DamageStage::Review));
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().get::<Health>(player).unwrap().current(), PLAYER_MAX_HEALTH);
        assert!(app.world().get::<Dead>(player).is_none());
    }

    #[test]
    fn an_attempt_observer_vetoes_a_lethal_hit_and_requests_can_be_halved() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        app.world_mut().add_observer(|mut attempt: On<DamageAttempt>| {
            if attempt.lethal {
                attempt.cancel();
            }
        });
        app.add_systems(
            Actors,
            (|mut damage: crate::request::Requests<DamageRequest>| {
                damage.for_each(|request| {
                    request.amount *= 0.5;
                    None
                })
            })
            .in_set(DamageStage::Resolve),
        );
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().get::<Health>(player).unwrap().current(), PLAYER_MAX_HEALTH);
        request(&mut app, player, 4.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().get::<Health>(player).unwrap().current(), PLAYER_MAX_HEALTH - 2.0);
    }

    fn cancel_and_heal(mut dying: On<ActorDying>, mut healths: Query<&mut Health>) {
        dying.event_mut().cancel();
        healths.get_mut(dying.entity).unwrap().set_current(5.0);
    }

    #[test]
    fn an_observer_can_cancel_a_death_and_nothing_death_related_is_sent() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        app.world_mut().add_observer(cancel_and_heal);
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().get::<Health>(player).unwrap().current(), 5.0);
        assert!(app.world().get::<Dead>(player).is_none());
        assert_eq!(app.world().resource::<Messages<PlayerDied>>().len(), 0);
        assert_eq!(app.world().resource::<Messages<DeathAnnounced>>().len(), 0);
        assert_eq!(app.world().resource::<Messages<DamageDealt>>().len(), 0);
        assert_eq!(app.world().resource::<Messages<BroadcastRequest>>().len(), 0);
    }

    #[test]
    fn an_uncancelled_death_runs_the_full_path_and_observers_see_the_context() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = seen.clone();
        let killer = app.world_mut().spawn(Player).id();
        app.world_mut().add_observer(move |dying: On<ActorDying>| {
            assert_eq!(dying.killer, Some(killer));
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 100.0, DamageSource::Player(killer));
        request(&mut app, player, 100.0, DamageSource::Player(killer));
        app.world_mut().run_schedule(Actors);
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert!(app.world().get::<Health>(player).unwrap().is_dead());
        assert!(app.world().get::<Dead>(player).is_some());
        assert_eq!(app.world().resource::<Messages<PlayerDied>>().len(), 1);
        assert_eq!(app.world().resource::<Messages<DeathAnnounced>>().len(), 1);
        let dealt: Vec<_> = app.world_mut().resource_mut::<Messages<DamageDealt>>().drain().collect();
        assert_eq!(dealt.len(), 1);
        assert!(dealt[0].lethal);
    }

    fn explosion_death(attacker_named: bool) -> DeathAnnounced {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let bomber = if attacker_named {
            app.world_mut().spawn((Player, PlayerIdentity::new("Alex".to_string(), String::new(), None))).id()
        } else {
            app.world_mut().spawn_empty().id()
        };
        let killer = std::sync::Arc::new(std::sync::Mutex::new(None));
        let seen = killer.clone();
        app.world_mut().add_observer(move |dying: On<ActorDying>| *seen.lock().unwrap() = dying.killer);
        let player = spawn_player(&mut app, Gamemode::Survival);
        let id = app.world_mut().resource_mut::<DamageIds>().allocate();
        app.world_mut()
            .write_message(DamageRequest::new(id, player, 100.0, DamageSource::Explosion(Some(bomber))).explosion(true));
        app.world_mut().run_schedule(Actors);
        let announced = app.world_mut().resource_mut::<Messages<DeathAnnounced>>().drain().next().unwrap();
        assert_eq!(*killer.lock().unwrap(), Some(bomber));
        announced
    }

    #[test]
    fn explosion_deaths_credit_and_name_the_attacker() {
        let announced = explosion_death(true);
        assert_eq!(announced.key, "death.attack.explosion.player");
        assert_eq!(announced.names, vec!["Steve".to_string(), "Alex".to_string()]);
    }

    #[test]
    fn an_unnamed_explosion_attacker_falls_back_to_the_plain_message() {
        let announced = explosion_death(false);
        assert_eq!(announced.key, "death.attack.explosion");
        assert_eq!(announced.names, vec!["Steve".to_string()]);
    }

    #[test]
    fn a_targeted_observer_only_sees_its_own_entity() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let watched = spawn_player(&mut app, Gamemode::Survival);
        let other = spawn_player(&mut app, Gamemode::Survival);
        app.world_mut().entity_mut(watched).observe(cancel_and_heal);
        request(&mut app, watched, 100.0, DamageSource::Generic);
        request(&mut app, other, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<Dead>(watched).is_none());
        assert_eq!(app.world().get::<Health>(watched).unwrap().current(), 5.0);
        assert!(app.world().get::<Dead>(other).is_some());
    }

    #[test]
    fn two_hits_in_one_tick_resolve_against_the_projected_hurt_window() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let player = spawn_player(&mut app, Gamemode::Survival);
        request(&mut app, player, 4.0, DamageSource::Generic);
        request(&mut app, player, 3.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().resource::<Messages<DamageResolved>>().len(), 1);
        assert_eq!(app.world().get::<Health>(player).unwrap().current(), 16.0);
    }

    fn spawn_mob(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                Health::new(10.0),
                Transform::at(Vec3::new(0.0, 64.0, 0.0)),
                DimensionId(0),
                crate::actor::orb::ExperienceReward::new(5, 5),
                crate::actor::ticking::Active,
            ))
            .id()
    }

    fn orb_value(app: &mut App) -> i32 {
        let world = app.world_mut();
        world.query::<&crate::actor::orb::ExperienceOrb>().iter(world).map(|orb| orb.value()).sum()
    }

    #[test]
    fn a_dead_mob_keeps_its_body_for_twenty_ticks_then_drops_experience_and_goes() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let killer = app.world_mut().spawn(Player).id();
        let mob = spawn_mob(&mut app);
        request(&mut app, mob, 100.0, DamageSource::Player(killer));
        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<Dead>(mob).is_some());
        assert_eq!(app.world().get::<DeathTime>(mob), Some(&DeathTime(0)));

        for tick in 1..=DEATH_BODY_TICKS {
            app.world_mut().run_schedule(Actors);
            assert_eq!(app.world().get::<DeathTime>(mob), Some(&DeathTime(tick)));
            assert!(app.world().get::<Despawn>(mob).is_none(), "removed at tick {tick}");
            assert_eq!(orb_value(&mut app), 0, "experience at tick {tick}");
        }

        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<Despawn>(mob).is_some());
        assert_eq!(orb_value(&mut app), 5);
    }

    #[test]
    fn a_dead_mob_cannot_be_damaged() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let mob = spawn_mob(&mut app);
        request(&mut app, mob, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        app.world_mut().resource_mut::<Messages<DamageDealt>>().drain().for_each(drop);
        request(&mut app, mob, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().resource::<Messages<DamageDealt>>().len(), 0);
    }

    #[test]
    fn a_dead_player_turns_invisible_at_tick_twenty_one_and_respawning_clears_it() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let player = spawn_player(&mut app, Gamemode::Survival);
        app.world_mut().entity_mut(player).insert((
            Player,
            PlayerFlags::default(),
            Transform::at(Vec3::new(0.0, 64.0, 0.0)),
            DimensionId(0),
            PendingTeleport::default(),
            crate::actor::ticking::Active,
        ));
        request(&mut app, player, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        for tick in 1..=DEATH_BODY_TICKS {
            app.world_mut().run_schedule(Actors);
            assert!(!app.world().get::<PlayerFlags>(player).unwrap().invisible, "invisible at tick {tick}");
        }
        assert_eq!(app.world().resource::<Messages<PlayerVanished>>().len(), 0);

        app.world_mut().run_schedule(Actors);
        assert!(app.world().get::<PlayerFlags>(player).unwrap().invisible);
        assert!(app.world().get::<Dead>(player).is_some());
        assert!(app.world().get::<Despawn>(player).is_none());
        assert_eq!(app.world().resource::<Messages<PlayerVanished>>().len(), 1);

        app.world_mut().run_schedule(Actors);
        assert_eq!(app.world().resource::<Messages<PlayerVanished>>().len(), 1);

        app.world_mut().write_message(RespawnRequest { entity: player });
        app.world_mut().run_schedule(Actors);
        assert!(!app.world().get::<PlayerFlags>(player).unwrap().invisible);
        assert!(app.world().get::<Dead>(player).is_none());
        assert!(app.world().get::<DeathTime>(player).is_none());
    }

    #[test]
    fn a_dead_player_asking_for_a_respawn_point_gets_one_before_respawning_and_a_living_one_does_not() {
        let mut app = test_app();
        app.add_message::<BroadcastRequest>();
        let alive = spawn_player(&mut app, Gamemode::Survival);
        let dead = spawn_player(&mut app, Gamemode::Survival);
        for player in [alive, dead] {
            app.world_mut()
                .entity_mut(player)
                .insert((Player, PlayerFlags::default(), Transform::at(Vec3::new(40.0, 80.0, 40.0)), DimensionId(0), PendingTeleport::default()));
        }
        request(&mut app, dead, 100.0, DamageSource::Generic);
        app.world_mut().run_schedule(Actors);
        app.world_mut().resource_mut::<Messages<RespawnPointFound>>().clear();

        app.world_mut().write_message(RespawnPointRequest { entity: alive });
        app.world_mut().write_message(RespawnPointRequest { entity: dead });
        app.world_mut().run_schedule(Actors);

        let expected = app
            .world_mut()
            .run_system_once(|levels: Levels, dimensions: Dimensions, registry: Res<BlockRegistry>| respawn_target(None, levels.default(), &dimensions, &registry))
            .unwrap();
        let found: Vec<RespawnPointFound> = app.world_mut().resource_mut::<Messages<RespawnPointFound>>().drain().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entity, dead);
        assert_eq!((found[0].dimension, found[0].feet), (expected.dimension, expected.feet));
        assert!(app.world().get::<Dead>(dead).is_some());
    }
}
