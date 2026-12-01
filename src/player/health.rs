use crate::Tick;
use crate::actor::storage::ActorIdentifier;
use crate::actor::viewers::Despawn;
use crate::chat::BroadcastMessage;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::dimension_type::DimensionType;
use crate::level::level::Level;
use crate::player::combat::{armor_of, reduce_for_armor, reduce_for_enchantments};
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::identity::PlayerIdentity;
use crate::player::spawn::{SpawnPoint, respawn_target};
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport, Player, PlayerTeleportMessage, teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use std::collections::HashSet;

pub const PLAYER_MAX_HEALTH: f32 = 20.0;
pub const VOID_DAMAGE: f32 = 4.0;
pub const VOID_DAMAGE_INTERVAL_TICKS: i64 = 10;
pub const HURT_TICKS: i64 = 10;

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

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Dead;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}

impl DamageSource {
    pub fn bypasses_invulnerability(self) -> bool {
        matches!(self, Self::Void | Self::Kill)
    }

    pub fn ignores_hurt_time(self) -> bool {
        matches!(self, Self::Kill)
    }

    pub fn reduced_by_armor(self) -> bool {
        matches!(self, Self::Player(_) | Self::Mob(_))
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
        self.absorption = absorption.max(0.0);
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

pub fn below_world(dimension: i32, feet_y: f32) -> bool {
    DimensionType::from_id(dimension).is_some_and(|dimension| feet_y < f32::from(dimension.min_sub_chunk_y()) * 16.0)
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
pub enum DamageSet {
    Request,
    Resolve,
    Apply,
    Done,
}

#[derive(Message, Clone, Debug)]
pub struct DamageRequest {
    pub id: DamageId,
    pub entity: Entity,
    pub amount: f32,
    pub source: DamageSource,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CancelDamage {
    pub id: DamageId,
}

#[derive(Message, Clone, Debug)]
pub struct DamageDealtMessage {
    pub entity: Entity,
    pub incoming: f32,
    pub amount: f32,
    pub source: DamageSource,
}

#[derive(Message, Clone, Debug)]
pub struct PlayerDeathMessage {
    pub entity: Entity,
    pub name: String,
    pub source: DamageSource,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RespawnRequestMessage {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct HealthChangedMessage {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerRespawnedMessage {
    pub entity: Entity,
    pub bed_missing: bool,
}

#[derive(Message, Clone, Debug)]
pub struct DeathAnnouncedMessage {
    pub entity: Entity,
    pub key: &'static str,
    pub names: Vec<String>,
}

pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DamageIds>()
            .add_message::<DamageRequest>()
            .add_message::<CancelDamage>()
            .add_message::<DamageDealtMessage>()
            .add_message::<PlayerDeathMessage>()
            .add_message::<RespawnRequestMessage>()
            .add_message::<HealthChangedMessage>()
            .add_message::<PlayerRespawnedMessage>()
            .add_message::<DeathAnnouncedMessage>()
            .add_message::<PlayerTeleportMessage>()
            .configure_sets(Tick, (DamageSet::Request, DamageSet::Resolve, DamageSet::Apply, DamageSet::Done).chain().in_set(GameSet::Actors))
            .add_systems(
                Tick,
                (
                    void_damage.in_set(DamageSet::Request),
                    (apply_damage, handle_respawn).chain().in_set(DamageSet::Apply),
                    (crate::actor::orb::spawn_mob_experience, crate::actor::item::spawn_mob_drops, remove_dead_mobs, announce_death)
                        .chain()
                        .in_set(DamageSet::Done),
                ),
            );
    }
}

type VoidTarget = (Entity, &'static Transform, &'static DimensionId, &'static Gamemode);
type Respawning = (
    &'static mut Health,
    &'static mut Transform,
    &'static mut PendingTeleport,
    &'static mut DimensionId,
    Option<&'static SpawnPoint>,
);
type Victim = (
    &'static mut Health,
    &'static mut HurtTime,
    Option<&'static Gamemode>,
    Option<&'static PlayerIdentity>,
    Option<&'static Effects>,
    Option<&'static PlayerInventory>,
);
type DeadMob = (With<Dead>, Without<Player>, Without<Despawn>);

pub fn void_damage(state: Res<ServerState>, players: Query<VoidTarget, (With<Player>, Without<Dead>)>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>) {
    if !void_damage_due(state.tick()) {
        return;
    }

    for (entity, transform, dimension, gamemode) in &players {
        if *gamemode == Gamemode::Spectator || !below_world(dimension.0, transform.position.y - PLAYER_EYE_HEIGHT) {
            continue;
        }
        requests.write(DamageRequest {
            id: ids.allocate(),
            entity,
            amount: VOID_DAMAGE,
            source: DamageSource::Void,
        });
    }
}

pub fn apply_damage(
    state: Res<ServerState>,
    items: Res<ItemRegistry>,
    mut vetoes: MessageReader<CancelDamage>,
    mut requests: MessageReader<DamageRequest>,
    mut victims: Query<Victim, Without<Dead>>,
    mut commands: Commands,
    mut dealt_writer: MessageWriter<DamageDealtMessage>,
    mut death_writer: MessageWriter<PlayerDeathMessage>,
) {
    let vetoed: HashSet<DamageId> = vetoes.read().map(|veto| veto.id).collect();

    for request in requests.read() {
        if vetoed.contains(&request.id) {
            continue;
        }
        let Ok((mut health, mut hurt, gamemode, identity, effects, inventory)) = victims.get_mut(request.entity) else {
            continue;
        };
        let mut amount = request.amount;
        if let Some(inventory) = inventory {
            if request.source.reduced_by_armor() {
                let (points, toughness) = armor_of(inventory, &items);
                amount = reduce_for_armor(amount, points, toughness);
            }
            amount = reduce_for_enchantments(amount, inventory.armor().slots(), request.source);
        }
        let amount = effects.map_or(amount, |effects| effects.reduce_damage(request.source, amount));
        let gamemode = gamemode.copied().unwrap_or_default();
        let usable = request.source.ignores_hurt_time() || (amount.is_finite() && amount > 0.0);
        if health.is_dead() || (gamemode.invulnerable() && !request.source.bypasses_invulnerability()) || !usable {
            continue;
        }
        let Some(amount) = hurt.admit(request.source, amount, state.tick()) else {
            continue;
        };

        match health.apply(request.source, amount, gamemode) {
            DamageOutcome::Ignored => {}
            DamageOutcome::Hurt { dealt } => {
                dealt_writer.write(DamageDealtMessage {
                    entity: request.entity,
                    incoming: request.amount,
                    amount: dealt,
                    source: request.source,
                });
            }
            DamageOutcome::Killed { dealt } => {
                commands.entity(request.entity).insert(Dead);
                dealt_writer.write(DamageDealtMessage {
                    entity: request.entity,
                    incoming: request.amount,
                    amount: dealt,
                    source: request.source,
                });
                if let Some(identity) = identity {
                    death_writer.write(PlayerDeathMessage {
                        entity: request.entity,
                        name: identity.name().to_string(),
                        source: request.source,
                    });
                }
            }
        }
    }
}

pub fn handle_respawn(
    mut requests: MessageReader<RespawnRequestMessage>,
    mut players: Query<Respawning, With<Dead>>,
    level: Res<Level>,
    registry: Res<BlockRegistry>,
    mut teleports: MessageWriter<PlayerTeleportMessage>,
    mut respawned: MessageWriter<PlayerRespawnedMessage>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let Ok((mut health, mut transform, mut pending, mut dimension, spawn)) = players.get_mut(request.entity) else {
            continue;
        };

        health.restore();
        commands.entity(request.entity).remove::<Dead>();

        let target = respawn_target(spawn, &level, &registry);
        dimension.0 = target.dimension;
        let (eye, rotation) = teleport(&mut transform, &mut pending, target.feet, None);
        teleports.write(PlayerTeleportMessage {
            entity: request.entity,
            eye,
            rotation,
        });
        if target.bed_missing {
            commands.entity(request.entity).remove::<SpawnPoint>();
        }
        respawned.write(PlayerRespawnedMessage {
            entity: request.entity,
            bed_missing: target.bed_missing,
        });
    }
}

pub fn remove_dead_mobs(dead: Query<Entity, DeadMob>, mut commands: Commands) {
    for entity in &dead {
        commands.entity(entity).insert(Despawn);
    }
}

fn mob_name(identifier: &str) -> String {
    format!("%entity.{}.name", identifier.strip_prefix("minecraft:").unwrap_or(identifier))
}

pub fn announce_death(
    mut reader: MessageReader<PlayerDeathMessage>,
    identities: Query<&PlayerIdentity>,
    kinds: Query<&ActorIdentifier>,
    mut broadcast: MessageWriter<BroadcastMessage>,
    mut announced: MessageWriter<DeathAnnouncedMessage>,
) {
    for death in reader.read() {
        let mut names = vec![death.name.clone()];
        match death.source {
            DamageSource::Player(attacker) => names.extend(identities.get(attacker).map(|identity| identity.name().to_string())),
            DamageSource::Mob(attacker) => names.extend(kinds.get(attacker).map(|kind| mob_name(kind.0))),
            _ => {}
        }
        announced.write(DeathAnnouncedMessage {
            entity: death.entity,
            key: death.source.death_message_key(),
            names: names.clone(),
        });

        broadcast.write(BroadcastMessage::translate(format!("%{}", death.source.death_message_key()), names));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::Messages;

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
        app.world_mut().write_message(DamageRequest { id, entity, amount, source });
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.insert_resource(ServerState::new())
            .insert_resource(Level::in_memory("test", 0))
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
        assert!(below_world(0, -64.1));
        assert!(!below_world(0, -64.0));
        assert!(below_world(1, -0.1));
        assert!(!below_world(1, 0.0));
        assert!(!below_world(99, -1000.0));
        assert!(void_damage_due(0) && void_damage_due(20) && !void_damage_due(5));
    }

    #[test]
    fn plugins_can_veto_damage_in_the_resolve_set() {
        let mut app = test_app();
        app.add_message::<BroadcastMessage>().add_systems(Tick, veto_generic.in_set(DamageSet::Resolve));
        let vetoed = spawn_player(&mut app, Gamemode::Survival);
        let hurt = spawn_player(&mut app, Gamemode::Survival);
        let doomed = spawn_player(&mut app, Gamemode::Survival);

        request(&mut app, vetoed, 5.0, DamageSource::Generic);
        request(&mut app, hurt, 5.0, DamageSource::Fall);
        request(&mut app, doomed, 0.0, DamageSource::Kill);
        app.world_mut().run_schedule(Tick);

        assert_eq!(app.world().get::<Health>(vetoed).unwrap().current(), PLAYER_MAX_HEALTH);
        assert_eq!(app.world().get::<Health>(hurt).unwrap().current(), 15.0);
        assert!(app.world().get::<Dead>(doomed).is_some());
        assert!(app.world().get::<Dead>(hurt).is_none());
        assert_eq!(app.world().resource::<Messages<DamageDealtMessage>>().len(), 2);
        assert_eq!(app.world().resource::<Messages<PlayerDeathMessage>>().len(), 1);
        assert_eq!(app.world().resource::<Messages<BroadcastMessage>>().len(), 1);
    }
}
