use crate::actor::kind::{ActorKind, SpawnContext, add_actor_packet, base_tag, read_spawn_context};
use crate::actor::physics::Physics;
use crate::actor::viewers::{Despawn, Viewers, send_to_viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::world_state::WorldState;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::experience::{Experience, split_orb_values};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, DamageSource, Dead, PlayerDeathMessage};
use crate::player::inventory::PlayerInventory;
use crate::player::tool::mining;
use crate::player::{PLAYER_EYE_HEIGHT, Player};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::block::{BlockBreakMessage, held_tool};
use bedrock::protocol::v662::packets::{LevelEventPacket, SetActorDataPacket, TakeItemActorPacket};
use bedrock::protocol::v662::types::{ActorRuntimeID, DataItem, PropertySyncData};
use bedrock::protocol::v766::enums::LevelEvent;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Component, Entity, EntityRef, Local, Query, Res, ResMut, With, Without, World};
use glam::Vec3;
use std::collections::HashSet;

pub const XP_ORB_IDENTIFIER: &str = "minecraft:xp_orb";

pub const ORB_SIZE: f32 = 0.25;
pub const ORB_GRAVITY: f32 = 0.03;
pub const ORB_DRAG: f32 = 0.98;
pub const ORB_PICKUP_DELAY_TICKS: u32 = 10;
pub const ORB_DESPAWN_TICKS: u32 = 6000;
pub const ORB_PICKUP_RADIUS: f32 = 1.0;
pub const ORB_ATTRACTION_RANGE: f32 = 7.25;
pub const ORB_MERGE_REACH: f32 = 0.5;
pub const MAX_ORB_VALUE: i32 = 2477;
pub const MAX_DEATH_EXPERIENCE: i32 = 100;
pub const DEATH_EXPERIENCE_PER_LEVEL: i32 = 7;

const ATTRACTION_STRENGTH: f32 = 0.1;
const MERGE_INTERVAL_TICKS: u32 = 10;
const MAX_MERGE_CHECKS_PER_RUN: usize = 2048;
const BODY_CENTER_BELOW_EYES: f32 = PLAYER_EYE_HEIGHT - 0.9;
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

pub fn block_experience(identifier: &str) -> Option<ExperienceReward> {
    let name = identifier.strip_prefix("minecraft:")?;
    let range = match name.strip_prefix("deepslate_").unwrap_or(name) {
        "coal_ore" => (0, 2),
        "diamond_ore" | "emerald_ore" => (3, 7),
        "lapis_ore" | "quartz_ore" => (2, 5),
        "redstone_ore" | "lit_redstone_ore" => (1, 5),
        "nether_gold_ore" => (0, 1),
        _ => return None,
    };
    Some(ExperienceReward::new(range.0, range.1))
}

pub fn death_experience(level: i32) -> i32 {
    level.saturating_mul(DEATH_EXPERIENCE_PER_LEVEL).min(MAX_DEATH_EXPERIENCE)
}

fn spawn_orb_kind(commands: &mut Commands, context: SpawnContext) -> Entity {
    ORB_KIND.spawn_base(commands, &context).insert(ExperienceOrb::new(1)).id()
}

pub const ORB_KIND: ActorKind = ActorKind::new(XP_ORB_IDENTIFIER, ORB_SIZE, ORB_SIZE, spawn_orb_kind)
    .physics(ORB_GRAVITY, ORB_DRAG)
    .spawn_packet(orb_spawn_packet)
    .storage(save_orb, load_orb);

pub fn spawn_orb(commands: &mut Commands, server_state: &mut ServerState, value: i32, position: Vec3, velocity: Vec3, dimension: i32) -> Entity {
    let mut context = SpawnContext::new(server_state, position, dimension);
    context.velocity = velocity;
    let entity = spawn_orb_kind(commands, context);
    commands.entity(entity).insert(ExperienceOrb::new(value));
    entity
}

pub fn spawn_orbs(commands: &mut Commands, server_state: &mut ServerState, total: i32, center: Vec3, dimension: i32) {
    let jitter = || rand::random::<f32>() * 0.5 - 0.25;
    for value in split_orb_values(total) {
        let position = center + Vec3::new(jitter(), 0.0, jitter());
        let velocity = Vec3::new(rand::random::<f32>() * 0.2 - 0.1, 0.2, rand::random::<f32>() * 0.2 - 0.1);
        spawn_orb(commands, server_state, value, position, velocity, dimension);
    }
}

fn value_item(value: i32) -> DataItem<BedrockProtocol> {
    DataItem {
        data_item_id: ActorDataIDs::Value,
        data_item_type: DataItemType::Int(value),
    }
}

pub fn orb_spawn_packet(kind: &ActorKind, entity: EntityRef) -> Option<BedrockProtocol> {
    let orb = entity.get::<ExperienceOrb>()?;
    let mut packet = add_actor_packet(kind, entity)?;
    if let BedrockProtocol::AddActorPacket(add) = &mut packet {
        add.actor_data.push(value_item(orb.value));
    }
    Some(packet)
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

pub fn load_orb(world: &mut World, nbt: &nbtx::Value, dimension: i32) -> Option<Entity> {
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

pub fn tick_orbs(mut orbs: Query<(Entity, &mut ExperienceOrb), Without<Despawn>>, mut commands: Commands) {
    for (entity, mut orb) in &mut orbs {
        if orb.tick() {
            commands.entity(entity).insert(Despawn);
        }
    }
}

fn body_center(eye: Vec3) -> Vec3 {
    eye - Vec3::new(0.0, BODY_CENTER_BELOW_EYES, 0.0)
}

type Attracting = (&'static Transform, &'static ChunkView, &'static Gamemode);
type Drifting = (&'static mut Transform, &'static DimensionId);
type Attractable = (With<ExperienceOrb>, Without<Despawn>);
type Attractor = (With<Player>, Without<Dead>, Without<ExperienceOrb>);

pub fn attract_orbs(mut orbs: Query<Drifting, Attractable>, players: Query<Attracting, Attractor>) {
    for (mut transform, dimension) in &mut orbs {
        let nearest = players
            .iter()
            .filter(|(_, view, gamemode)| view.dimension == dimension.0 && gamemode.allows_interaction())
            .map(|(player, ..)| body_center(player.position) - transform.position)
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

type MergeOrb<'a> = (Entity, &'a mut ExperienceOrb, &'a ActorId, &'a Transform, &'a DimensionId, &'a Viewers);

pub fn merge_orbs(mut orbs: Query<MergeOrb, Without<Despawn>>, mut sessions: Query<&mut Session>, mut commands: Commands, mut ticks: Local<u32>) {
    *ticks += 1;
    if *ticks < MERGE_INTERVAL_TICKS {
        return;
    }
    *ticks = 0;

    let reach = ORB_SIZE + ORB_MERGE_REACH;
    let mut removed = HashSet::new();
    let mut checks = 0;
    let mut pairs = orbs.iter_combinations_mut();
    while let Some([first, second]) = pairs.fetch_next() {
        checks += 1;
        if checks > MAX_MERGE_CHECKS_PER_RUN {
            break;
        }
        let (
            (first_entity, mut first_orb, first_actor, first_transform, first_dimension, first_viewers),
            (second_entity, mut second_orb, second_actor, second_transform, second_dimension, second_viewers),
        ) = (first, second);
        if first_dimension.0 != second_dimension.0 || removed.contains(&first_entity) || removed.contains(&second_entity) {
            continue;
        }
        let (a, b) = (first_transform.position, second_transform.position);
        if (a.x - b.x).abs() > reach || (a.z - b.z).abs() > reach || (a.y - b.y).abs() > reach || !first_orb.can_absorb(&second_orb) {
            continue;
        }

        let first_is_target = first_orb.value >= second_orb.value;
        let (target, source, target_actor, source_entity, target_viewers) = if first_is_target {
            (&mut *first_orb, &mut *second_orb, first_actor, second_entity, first_viewers)
        } else {
            (&mut *second_orb, &mut *first_orb, second_actor, first_entity, second_viewers)
        };
        target.absorb(source);
        removed.insert(source_entity);
        commands.entity(source_entity).insert(Despawn);
        send_to_viewers(target_viewers, &mut sessions, &value_packet(target_actor, target.value));
    }
}

fn value_packet(actor: &ActorId, value: i32) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: vec![value_item(value)],
            synced_properties: PropertySyncData {
                int_entries_list: vec![],
                float_entries_list: vec![],
            },
            tick: 0,
        }
        .into(),
    )
}

type Collectable<'a> = (Entity, &'a ExperienceOrb, &'a ActorId, &'a Transform, &'a DimensionId, &'a Viewers);
type Collecting = (Entity, &'static mut Experience, &'static ActorId, &'static Transform, &'static ChunkView, &'static Gamemode);

pub fn handle_orb_pickup(mut players: Query<Collecting, (With<Player>, Without<Dead>)>, orbs: Query<Collectable, Without<Despawn>>, mut sessions: Query<&mut Session>, mut commands: Commands) {
    for (entity, orb, orb_actor, orb_transform, dimension, viewers) in &orbs {
        if !orb.can_be_picked_up() {
            continue;
        }
        let nearest = players
            .iter()
            .filter(|(player, _, _, _, view, gamemode)| {
                view.dimension == dimension.0 && gamemode.allows_interaction() && sessions.get(*player).is_ok_and(|session| session.get_state() == SessionState::Play)
            })
            .map(|(player, _, _, transform, ..)| (player, body_center(transform.position).distance(orb_transform.position)))
            .filter(|(_, distance)| *distance <= ORB_PICKUP_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((player, _)) = nearest else { continue };
        let Ok((_, mut experience, player_actor, ..)) = players.get_mut(player) else { continue };

        experience.add_points(orb.value);
        let take = BedrockProtocol::TakeItemActorPacket(
            TakeItemActorPacket {
                item_runtime_id: ActorRuntimeID(orb_actor.runtime_id),
                actor_runtime_id: ActorRuntimeID(player_actor.runtime_id),
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &take);
        if let Ok(mut session) = sessions.get_mut(player) {
            let position = orb_transform.position;
            session.send(BedrockProtocol::LevelEventPacket(
                LevelEventPacket {
                    event_id: LevelEvent::SoundExperienceOrbPickup as i32,
                    position: (position.x, position.y, position.z),
                    data: 0,
                }
                .into(),
            ));
        }
        commands.entity(entity).insert(Despawn);
    }
}

pub fn spawn_block_experience(
    mut reader: MessageReader<BlockBreakMessage>,
    players: Query<(&Gamemode, &ChunkView, &PlayerInventory)>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for msg in reader.read() {
        let Ok((gamemode, view, inventory)) = players.get(msg.entity) else { continue };
        if *gamemode == Gamemode::Creative {
            continue;
        }
        let identifier = blocks.get_permutation(msg.block_id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
        let Some(reward) = block_experience(identifier) else { continue };
        if !mining(identifier, held_tool(inventory, &items)).can_harvest {
            continue;
        }
        spawn_orbs(&mut commands, &mut server_state, reward.roll(), msg.position.as_vec3() + Vec3::splat(0.5), view.dimension);
    }
}

type Slain = (&'static Transform, &'static DimensionId, &'static ExperienceReward);
type SlainMob = (With<Dead>, Without<Player>, Without<Despawn>);

pub fn spawn_mob_experience(mut reader: MessageReader<DamageDealtMessage>, mobs: Query<Slain, SlainMob>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for dealt in reader.read() {
        if !matches!(dealt.source, DamageSource::Player(_)) {
            continue;
        }
        let Ok((transform, dimension, reward)) = mobs.get(dealt.entity) else { continue };
        spawn_orbs(&mut commands, &mut server_state, reward.roll(), transform.position + Vec3::new(0.0, ORB_SIZE, 0.0), dimension.0);
    }
}

pub fn lose_experience_on_death(
    mut deaths: MessageReader<PlayerDeathMessage>,
    world_state: Res<WorldState>,
    mut players: Query<(&Transform, &ChunkView, &Gamemode, &mut Experience)>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        let Ok((transform, view, gamemode, mut experience)) = players.get_mut(death.entity) else {
            continue;
        };
        if !crate::actor::item::drops_on_death(*gamemode, world_state.rules.keep_inventory) {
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

    #[test]
    fn ore_rewards_follow_the_vanilla_ranges() {
        let range = |name: &str| block_experience(name).map(|reward| (reward.min, reward.max));
        assert_eq!(range("minecraft:coal_ore"), Some((0, 2)));
        assert_eq!(range("minecraft:deepslate_diamond_ore"), Some((3, 7)));
        assert_eq!(range("minecraft:lapis_ore"), Some((2, 5)));
        assert_eq!(range("minecraft:lit_redstone_ore"), Some((1, 5)));
        assert_eq!(range("minecraft:quartz_ore"), Some((2, 5)));
        assert_eq!(range("minecraft:stone"), None);
        assert_eq!(range("coal_ore"), None);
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
    fn orbs_round_trip_through_storage() {
        use crate::actor::kind::ActorRegistry;
        use crate::level::Level;
        use crate::level::dimension_type::DimensionType;
        use bevy_ecs::system::RunSystemOnce;

        let directory = std::env::temp_dir().join(format!("chorus_orb_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(ServerState::new());
        world.insert_resource(ActorRegistry::vanilla());
        let level = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let storage = level.storage().cloned().expect("storage opens");
        world.insert_resource(level);

        let position = Vec3::new(20.5, 64.0, -3.25);
        let context = SpawnContext {
            actor: ActorId { unique_id: 77, runtime_id: 7 },
            position,
            rotation: glam::Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: 0,
        };
        let entity = ORB_KIND.spawn_in_world(&mut world, context);
        world.entity_mut(entity).insert(ExperienceOrb::restore(37, 120));

        crate::actor::storage::save_all_actors(&mut world);
        world.despawn(entity);
        let saved = storage.load_entities(DimensionType::Overworld, 1, -1).unwrap();
        assert_eq!(saved.len(), 1);

        let loaded = load_orb(&mut world, &saved[0], 0).expect("orb loads");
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
