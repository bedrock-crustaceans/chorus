use crate::actor::item::NoBlockDrops;
use crate::actor::kind::{ActorKind, SpawnContext, base_tag, read_spawn_context};
use crate::actor::physics::Physics;
use crate::actor::query::ActorView;
use crate::actor::spatial::{Bucket, bucket, for_each_nearby_pair};
use crate::actor::ticking::{Active, Persistent};
use crate::actor::viewers::Despawn;
use crate::block::BlockId;
use crate::block::component::experience_drop_component::ExperienceDropComponent;
use crate::block_edit::{BlockBroken, held_tool};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::{InventoryActivity, PlayerInventory};
use crate::item::ItemTaken;
use crate::item::item_data::enchantment;
use crate::level::{DimensionId, LevelStates};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::experience::{Experience, split_orb_values};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, Dead, DeathTime, PlayerDied, body_expired};
use crate::player::tool::mining;
use crate::player::{NoPickup, Player};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Local, Query, Res, ResMut, With, Without, World};
use glam::Vec3;
use std::collections::HashSet;

#[derive(Message, Clone, Copy, Debug)]
pub struct ExperienceOrbChanged {
    pub orb: Entity,
    pub value: i32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ExperienceCollected {
    pub player: Entity,
    pub position: Vec3,
}

pub const XP_ORB_IDENTIFIER: &str = crate::protocol::identifiers::XP_ORB_ACTOR;

pub const ORB_SIZE: f32 = 0.25;
pub const ORB_GRAVITY: f32 = 0.03;
pub const ORB_DRAG: f32 = 0.98;
pub const ORB_PICKUP_DELAY_TICKS: u32 = 10;
pub const ORB_DESPAWN_TICKS: u32 = 6000;
pub const ORB_PICKUP_RADIUS: f32 = 1.0;
pub const ORB_ATTRACTION_RANGE: f32 = 7.25;
pub const ORB_MERGE_REACH: f32 = 0.5;
pub const MAX_ORB_VALUE: i32 = 2477;
const PLAYER_KILL_CREDIT_TICKS: i64 = 100;
pub const MAX_DEATH_EXPERIENCE: i32 = 100;
pub const DEATH_EXPERIENCE_PER_LEVEL: i32 = 7;

const ATTRACTION_STRENGTH: f32 = 0.1;
const MERGE_INTERVAL_TICKS: u32 = 10;
const DEATH_DROP_BELOW_EYES: f32 = 0.3;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExperienceOrb {
    value: i32,
    age: u32,
    pickup_delay: u32,
}

impl ExperienceOrb {
    pub fn new(value: i32) -> Self {
        Self {
            value: value.clamp(1, MAX_ORB_VALUE),
            age: 0,
            pickup_delay: ORB_PICKUP_DELAY_TICKS,
        }
    }

    pub fn restore(value: i32, age: u32) -> Self {
        Self {
            age,
            pickup_delay: 0,
            ..Self::new(value)
        }
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn age(&self) -> u32 {
        self.age
    }

    pub fn can_be_picked_up(&self) -> bool {
        self.pickup_delay == 0
    }

    fn tick(&mut self) -> bool {
        self.pickup_delay = self.pickup_delay.saturating_sub(1);
        self.age += 1;
        self.age >= ORB_DESPAWN_TICKS
    }

    fn can_absorb(&self, other: &Self) -> bool {
        self.value + other.value <= MAX_ORB_VALUE
    }

    fn absorb(&mut self, other: &mut Self) {
        self.value += other.value;
        self.age = self.age.min(other.age);
        other.value = 0;
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct ExperienceReward {
    pub min: i32,
    pub max: i32,
}

impl ExperienceReward {
    pub const fn new(min: i32, max: i32) -> Self {
        Self { min, max }
    }

    pub fn roll(&self) -> i32 {
        random_between(self.min, self.max)
    }
}

fn random_between(min: i32, max: i32) -> i32 {
    if max <= min {
        return min;
    }
    (min + (rand::random::<f32>() * (max - min + 1) as f32) as i32).min(max)
}

pub fn block_experience(blocks: &BlockRegistry, block_id: BlockId) -> Option<ExperienceReward> {
    blocks.component::<ExperienceDropComponent>(block_id).map(|drop| ExperienceReward::new(drop.min, drop.max))
}

pub fn death_experience(level: i32) -> i32 {
    level.saturating_mul(DEATH_EXPERIENCE_PER_LEVEL).min(MAX_DEATH_EXPERIENCE)
}

fn spawn_orb_kind(kind: &ActorKind, commands: &mut Commands, context: SpawnContext) -> Entity {
    kind.spawn_base(commands, &context).insert(ExperienceOrb::new(1)).id()
}

pub const ORB_KIND: ActorKind = ActorKind::new(XP_ORB_IDENTIFIER, ORB_SIZE, ORB_SIZE)
    .spawner(spawn_orb_kind)
    .physics(ORB_GRAVITY, ORB_DRAG)
    .storage(save_orb, load_orb);

pub fn spawn_orb(commands: &mut Commands, server_state: &mut ServerState, value: i32, position: Vec3, velocity: Vec3, dimension: DimensionId) -> Entity {
    let mut context = SpawnContext::new(server_state, position, dimension);
    context.velocity = velocity;
    let entity = ORB_KIND.spawn_with(commands, context);
    commands.entity(entity).insert(ExperienceOrb::new(value));
    entity
}

pub fn spawn_orbs(commands: &mut Commands, server_state: &mut ServerState, total: i32, center: Vec3, dimension: DimensionId) {
    for value in split_orb_values(total) {
        let velocity = Vec3::new((rand::random::<f32>() * 0.2 - 0.1) * 2.0, rand::random::<f32>() * 0.2 * 2.0, (rand::random::<f32>() * 0.2 - 0.1) * 2.0);
        spawn_orb(commands, server_state, value, center, velocity, dimension);
    }
}

pub fn save_orb(world: &World, entity: Entity) -> Option<nbtx::Value> {
    let entity = world.get_entity(entity).ok()?;
    let (orb, actor, transform) = (entity.get::<ExperienceOrb>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let on_ground = entity.get::<Physics>().is_some_and(|physics| physics.on_ground);
    let mut tag = base_tag(XP_ORB_IDENTIFIER, actor, transform, on_ground, 0.0);
    tag.insert("Value".into(), nbtx::Value::Short(orb.value as i16));
    tag.insert("Age".into(), nbtx::Value::Short(orb.age.min(i16::MAX as u32) as i16));
    Some(nbtx::Value::Compound(tag))
}

pub fn load_orb(world: &mut World, nbt: &nbtx::Value, dimension: DimensionId) -> Option<Entity> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    let short = |key: &str| match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Short(value)) => i32::from(*value),
        _ => 0,
    };
    let context = read_spawn_context(world, tag, dimension, 0.0)?;
    let entity = ORB_KIND.spawn_in_world(world, context);
    world.entity_mut(entity).insert(ExperienceOrb::restore(short("Value"), short("Age").max(0) as u32));
    Some(entity)
}

pub fn tick_orbs(mut orbs: Query<(Entity, &mut ExperienceOrb, Has<Persistent>), (Without<Despawn>, With<Active>)>, mut commands: Commands) {
    for (entity, mut orb, persistent) in &mut orbs {
        if !persistent && orb.tick() {
            commands.entity(entity).insert(Despawn);
        }
    }
}

type Attracting = (ActorView, &'static ChunkView, &'static Gamemode);
type Drifting = (&'static mut Transform, &'static DimensionId);
type Attractable = (With<ExperienceOrb>, Without<Despawn>, With<Active>);
type Attractor = (With<Player>, Without<Dead>, Without<ExperienceOrb>, Without<NoPickup>);

pub fn attract_orbs(mut orbs: Query<Drifting, Attractable>, players: Query<Attracting, Attractor>) {
    for (mut transform, dimension) in &mut orbs {
        let nearest = players
            .iter()
            .filter(|(_, view, gamemode)| view.dimension == *dimension && gamemode.allows_interaction())
            .map(|(player, ..)| player.centre() - transform.position)
            .filter(|delta| delta.length() < ORB_ATTRACTION_RANGE)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        let Some(delta) = nearest else { continue };
        let scaled = delta / ORB_ATTRACTION_RANGE;
        let distance = scaled.length();
        if distance <= f32::EPSILON {
            continue;
        }
        let strength = (1.0 - distance).powi(2) * ATTRACTION_STRENGTH;
        transform.velocity += scaled / distance * strength;
    }
}

type MergeOrb<'a> = (Entity, &'a mut ExperienceOrb, &'a Transform, &'a DimensionId);

pub fn merge_orbs(mut orbs: Query<MergeOrb, (Without<Despawn>, With<Active>)>, mut changes: MessageWriter<ExperienceOrbChanged>, mut commands: Commands, mut ticks: Local<u32>) {
    *ticks += 1;
    if *ticks < MERGE_INTERVAL_TICKS {
        return;
    }
    *ticks = 0;

    let reach = ORB_SIZE + ORB_MERGE_REACH;
    let located: Vec<(Entity, Bucket)> = orbs.iter().map(|(entity, _, transform, dimension)| (entity, bucket(*dimension, transform.position))).collect();
    let mut removed = HashSet::new();
    for_each_nearby_pair(&located, |first, second| {
        if removed.contains(&first) || removed.contains(&second) {
            return;
        }
        let Ok([(_, mut first_orb, first_transform, _), (_, mut second_orb, second_transform, _)]) = orbs.get_many_mut([first, second]) else {
            return;
        };
        let (a, b) = (first_transform.position, second_transform.position);
        if (a.x - b.x).abs() > reach || (a.z - b.z).abs() > reach || (a.y - b.y).abs() > reach || !first_orb.can_absorb(&second_orb) {
            return;
        }

        let (target, source, target_entity, source_entity) = if first_orb.value >= second_orb.value {
            (&mut *first_orb, &mut *second_orb, first, second)
        } else {
            (&mut *second_orb, &mut *first_orb, second, first)
        };
        target.absorb(source);
        removed.insert(source_entity);
        commands.entity(source_entity).insert(Despawn);
        changes.write(ExperienceOrbChanged {
            orb: target_entity,
            value: target.value,
        });
    });
}

type Collectable<'a> = (Entity, &'a ExperienceOrb, &'a ActorId, &'a Transform, &'a DimensionId);
type Collecting = (Entity, &'static mut Experience, &'static ActorId, ActorView, &'static ChunkView, &'static Gamemode);

pub fn handle_orb_pickup(
    mut players: Query<Collecting, (With<Player>, Without<Dead>, Without<NoPickup>)>,
    orbs: Query<Collectable, Without<Despawn>>,
    sessions: Query<&Session>,
    mut taken: MessageWriter<ItemTaken>,
    mut collected: MessageWriter<ExperienceCollected>,
    mut commands: Commands,
) {
    for (entity, orb, orb_actor, orb_transform, dimension) in &orbs {
        if !orb.can_be_picked_up() {
            continue;
        }
        let nearest = players
            .iter()
            .filter(|(player, _, _, _, view, gamemode)| {
                view.dimension == *dimension && gamemode.allows_interaction() && sessions.get(*player).is_ok_and(|session| session.get_state() == SessionState::Play)
            })
            .map(|(player, _, _, actor, ..)| (player, actor.centre().distance(orb_transform.position)))
            .filter(|(_, distance)| *distance <= ORB_PICKUP_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((player, _)) = nearest else { continue };
        let Ok((_, mut experience, player_actor, ..)) = players.get_mut(player) else { continue };

        experience.add_points(orb.value);
        taken.write(ItemTaken {
            item_entity: entity,
            dimension_id: *dimension,
            item_unique_id: orb_actor.unique_id,
            item_runtime_id: orb_actor.runtime_id,
            player_runtime_id: player_actor.runtime_id,
        });
        collected.write(ExperienceCollected {
            player,
            position: orb_transform.position,
        });
        commands.entity(entity).insert(Despawn);
    }
}

pub fn spawn_block_experience(
    mut reader: MessageReader<BlockBroken>,
    players: Query<(&Gamemode, Has<NoBlockDrops>, &PlayerInventory)>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for msg in reader.read() {
        let Ok((gamemode, no_drops, inventory)) = players.get(msg.entity) else { continue };
        if *gamemode == Gamemode::Creative || no_drops {
            continue;
        }
        let identifier = blocks.get_permutation(msg.block_id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
        let Some(reward) = block_experience(&blocks, msg.block_id) else { continue };
        if inventory.held_item().enchantment_level(enchantment::SILK_TOUCH) > 0 || !mining(identifier, held_tool(inventory, &items)).can_harvest {
            continue;
        }
        spawn_orbs(&mut commands, &mut server_state, reward.roll(), msg.position.as_vec3() + Vec3::splat(0.5), msg.dimension);
    }
}

pub fn spawn_earned_experience(mut reader: MessageReader<InventoryActivity>, players: Query<(ActorView, &ChunkView)>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for message in reader.read() {
        let InventoryActivity::ExperienceEarned { entity, amount } = message else { continue };
        let Ok((actor, view)) = players.get(*entity) else { continue };
        spawn_orbs(&mut commands, &mut server_state, *amount, actor.feet(), view.dimension);
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct LastPlayerHit(i64);

type SlainMob = (Without<Player>, Without<Despawn>);

#[derive(Component, Clone, Copy, Debug)]
pub struct ExperienceOwed;

pub fn mark_experience_owed(
    mut reader: MessageReader<DamageDealt>,
    mobs: Query<(Option<&LastPlayerHit>, Has<Dead>), (With<ExperienceReward>, SlainMob)>,
    killers: Query<(), With<Player>>,
    server_state: Res<ServerState>,
    mut commands: Commands,
) {
    let tick = server_state.tick();
    for dealt in reader.read() {
        let Ok((last_hit, dead)) = mobs.get(dealt.entity) else { continue };
        let by_player = dealt.source.attacker().is_some_and(|attacker| killers.contains(attacker));
        if by_player && !dead {
            commands.entity(dealt.entity).insert(LastPlayerHit(tick));
        }
        let recently_hit = last_hit.is_some_and(|LastPlayerHit(hit)| tick - hit <= PLAYER_KILL_CREDIT_TICKS);
        if dead && (by_player || recently_hit) {
            commands.entity(dealt.entity).insert(ExperienceOwed);
        }
    }
}

type Rewarding = (&'static Transform, &'static DimensionId, &'static ExperienceReward, &'static DeathTime);

pub fn spawn_death_experience(owed: Query<(Entity, Rewarding), (With<ExperienceOwed>, With<Dead>, SlainMob)>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for (entity, (transform, dimension, reward, time)) in &owed {
        if !body_expired(*time) {
            continue;
        }
        commands.entity(entity).remove::<ExperienceOwed>();
        spawn_orbs(&mut commands, &mut server_state, reward.roll(), transform.position + Vec3::new(0.0, ORB_SIZE, 0.0), *dimension);
    }
}

pub fn lose_experience_on_death(
    mut deaths: MessageReader<PlayerDied>,
    states: LevelStates,
    mut players: Query<(&Transform, &ChunkView, &Gamemode, &mut Experience)>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        let Ok((transform, view, gamemode, mut experience)) = players.get_mut(death.entity) else {
            continue;
        };
        if !crate::actor::item::drops_on_death(*gamemode, states.state_or_default(view.dimension).rules.keep_inventory) {
            continue;
        }
        let position = transform.position - Vec3::new(0.0, DEATH_DROP_BELOW_EYES, 0.0);
        spawn_orbs(&mut commands, &mut server_state, death_experience(experience.level()), position, view.dimension);
        experience.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_stack::ItemStack;
    use crate::player::health::DamageSource;
    use bevy_ecs::schedule::IntoScheduleConfigs;
    use chorus_vanilla_data::VanillaBlocks;
    use glam::IVec3;

    #[test]
    fn ore_rewards_follow_the_vanilla_ranges() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let range = |name: &str| blocks.get_block_id(name).and_then(|id| block_experience(&blocks, id)).map(|reward| (reward.min, reward.max));
        assert_eq!(range("minecraft:coal_ore"), Some((0, 2)));
        assert_eq!(range("minecraft:deepslate_diamond_ore"), Some((3, 7)));
        assert_eq!(range("minecraft:lapis_ore"), Some((2, 5)));
        assert_eq!(range("minecraft:lit_redstone_ore"), Some((1, 5)));
        assert_eq!(range("minecraft:quartz_ore"), Some((2, 5)));
        assert_eq!(range("minecraft:stone"), None);
    }

    #[test]
    fn rolls_stay_inside_the_range() {
        let reward = ExperienceReward::new(3, 7);
        for _ in 0..200 {
            assert!((3..=7).contains(&reward.roll()));
        }
        assert_eq!(ExperienceReward::new(2, 2).roll(), 2);
    }

    #[test]
    fn death_experience_is_seven_per_level_up_to_one_hundred() {
        assert_eq!(
            [death_experience(0), death_experience(1), death_experience(14), death_experience(15), death_experience(i32::MAX)],
            [0, 7, 98, 100, 100]
        );
    }

    #[test]
    fn orbs_merge_up_to_the_largest_orb_size_and_expire() {
        let mut target = ExperienceOrb::new(1500);
        let mut source = ExperienceOrb::new(1000);
        assert!(!target.can_absorb(&source));
        source = ExperienceOrb::new(500);
        assert!(target.can_absorb(&source));
        target.absorb(&mut source);
        assert_eq!(target.value(), 2000);

        let mut old = ExperienceOrb::restore(5, ORB_DESPAWN_TICKS - 2);
        assert!(!old.tick());
        assert!(old.tick());
    }

    #[test]
    fn orbs_merge_wherever_they_are_in_iteration_order() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<ExperienceOrbChanged>>();
        for index in 0..200 {
            world.spawn((
                ExperienceOrb::new(1),
                Transform::at(Vec3::new(index as f32 * 4.0, 64.0, 0.0)),
                DimensionId(0),
                crate::actor::ticking::Active,
            ));
        }
        let first = world
            .spawn((ExperienceOrb::new(1), Transform::at(Vec3::new(-10.0, 64.0, 0.0)), DimensionId(0), crate::actor::ticking::Active))
            .id();
        let second = world
            .spawn((ExperienceOrb::new(1), Transform::at(Vec3::new(-10.2, 64.0, 0.0)), DimensionId(0), crate::actor::ticking::Active))
            .id();

        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems(merge_orbs);
        for _ in 0..MERGE_INTERVAL_TICKS {
            schedule.run(&mut world);
        }

        assert!(world.get::<Despawn>(first).is_some() != world.get::<Despawn>(second).is_some());
    }

    #[test]
    fn an_old_orb_despawns_unless_it_is_persistent() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        let old = || ExperienceOrb::restore(1, ORB_DESPAWN_TICKS - 1);
        let expiring = world.spawn((old(), crate::actor::ticking::Active)).id();
        let kept = world.spawn((old(), crate::actor::ticking::Active, Persistent)).id();
        world.run_system_once(tick_orbs).unwrap();
        assert!(world.get::<Despawn>(expiring).is_some());
        assert!(world.get::<Despawn>(kept).is_none());
    }

    #[test]
    fn players_without_block_drops_mine_ore_without_experience() {
        let mut world = World::new();
        world.insert_resource(ServerState::new());
        world.init_resource::<bevy_ecs::message::Messages<BlockBroken>>();
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let ore = blocks.get_block_id("minecraft:diamond_ore").unwrap();
        let items = ItemRegistry::vanilla();
        let pickaxe = items.get("minecraft:iron_pickaxe").unwrap();
        world.insert_resource(blocks);
        world.insert_resource(items);
        let miner = |world: &mut World| {
            let mut inventory = PlayerInventory::new();
            inventory.main_mut().set(
                0,
                ItemStack {
                    id: pickaxe,
                    count: 1,
                    ..ItemStack::default()
                },
            );
            world.spawn((Gamemode::Survival, inventory)).id()
        };
        let free = miner(&mut world);
        let barred = miner(&mut world);
        world.entity_mut(barred).insert(NoBlockDrops);
        let orbs = |world: &mut World| world.query::<&ExperienceOrb>().iter(world).count();
        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems(spawn_block_experience);
        for (entity, expected) in [(barred, 0), (free, 1)] {
            world.write_message(BlockBroken {
                entity,
                dimension: DimensionId(0),
                position: IVec3::ZERO,
                block_id: ore,
                sequence: None,
                timing: None,
            });
            schedule.run(&mut world);
            assert_eq!(orbs(&mut world) > 0, expected > 0);
        }
    }

    #[test]
    fn a_mob_a_player_hit_recently_gives_experience_when_its_body_expires() {
        let mut world = World::new();
        world.insert_resource(ServerState::new());
        world.init_resource::<bevy_ecs::message::Messages<DamageDealt>>();
        let player = world.spawn(Player).id();
        let mob = |world: &mut World| world.spawn((Transform::at(Vec3::new(0.0, 64.0, 0.0)), DimensionId(0), ExperienceReward::new(5, 5))).id();
        let hit = mob(&mut world);
        let untouched = mob(&mut world);
        let deal = |world: &mut World, entity: Entity, source: DamageSource| {
            world.write_message(DamageDealt::new(entity, 1.0, source));
        };
        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems((mark_experience_owed, spawn_death_experience).chain());
        let orbs = |world: &mut World| world.query::<&ExperienceOrb>().iter(world).map(|orb| orb.value()).sum::<i32>();

        deal(&mut world, hit, DamageSource::Player(player));
        schedule.run(&mut world);
        assert_eq!(orbs(&mut world), 0);

        world.entity_mut(hit).insert(Dead);
        world.entity_mut(untouched).insert(Dead);
        deal(&mut world, hit, DamageSource::Fall);
        deal(&mut world, untouched, DamageSource::Fall);
        schedule.run(&mut world);
        assert_eq!(orbs(&mut world), 0);

        world.entity_mut(hit).insert(DeathTime(crate::player::health::DEATH_BODY_TICKS));
        schedule.run(&mut world);
        assert_eq!(orbs(&mut world), 0);

        world.entity_mut(hit).insert(DeathTime(crate::player::health::DEATH_BODY_TICKS + 1));
        world.entity_mut(untouched).insert(DeathTime(crate::player::health::DEATH_BODY_TICKS + 1));
        schedule.run(&mut world);
        assert_eq!(orbs(&mut world), 5);
        schedule.run(&mut world);
        assert_eq!(orbs(&mut world), 5);
    }

    #[test]
    fn orbs_round_trip_through_storage() {
        use crate::actor::kind::ActorRegistry;
        use crate::level::dimension_type::DimensionType;
        use crate::level::{DefaultLevel, Level};
        use bevy_ecs::system::RunSystemOnce;

        let directory = std::env::temp_dir().join(format!("chorus_orb_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(ServerState::new());
        let mut kinds = ActorRegistry::default();
        kinds.register(ORB_KIND);
        world.insert_resource(kinds);
        let (level, _) = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let storage = level.storage().cloned().expect("storage opens");
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));

        let position = Vec3::new(20.5, 64.0, -3.25);
        let context = SpawnContext {
            actor: ActorId { unique_id: 77, runtime_id: 7 },
            position,
            rotation: glam::Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: DimensionId(0),
        };
        let entity = ORB_KIND.spawn_in_world(&mut world, context);
        world.entity_mut(entity).insert(ExperienceOrb::restore(37, 120));

        crate::actor::storage::save_all_actors(&mut world);
        world.despawn(entity);
        let saved = storage.load_entities(DimensionType::Overworld, 1, -1).unwrap();
        assert_eq!(saved.len(), 1);

        let loaded = load_orb(&mut world, &saved[0], DimensionId(0)).expect("orb loads");
        let loaded = world.entity(loaded);
        let orb = loaded.get::<ExperienceOrb>().unwrap();
        assert_eq!((orb.value(), orb.age()), (37, 120));
        assert_eq!(loaded.get::<ActorId>().unwrap().unique_id, 77);
        assert!((loaded.get::<Transform>().unwrap().position - position).length() < 1e-5);

        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }
}
