use crate::actor::ai::AiRng;
use crate::actor::hostile::{BurnsInDaylight, Hostile};
use crate::actor::kind::{ActorKind, ActorRegistry, SpawnContext};
use crate::actor::mob::{PIG_IDENTIFIER, Passive, ZOMBIE_IDENTIFIER};
use crate::actor::physics::BlockCollision;
use crate::actor::storage::{ActorIdentifier, ActorLoadQueue};
use crate::actor::viewers::{Despawn, Viewers, send_to_viewers};
use crate::core::config::LevelConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::world_state::{Difficulty, WorldState};
use crate::level::{DimensionId, Level};
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::Player;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Dead};
use crate::registry::block_registry::BlockRegistry;
use crate::server::ServerState;
use crate::world::tick_area::simulated_chunks;
use bedrock::protocol::v662::enums::ActorFlags;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::types::{ActorRuntimeID, DataItem, PropertySyncData};
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Local, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

pub const OVERWORLD: i32 = 0;
pub const NIGHT_START: i64 = 12600;
pub const NIGHT_END: i64 = 23400;
pub const MIN_PLAYER_DISTANCE: f32 = 24.0;
pub const HOSTILE_INTERVAL: i64 = 40;
pub const HOSTILE_ATTEMPTS: usize = 8;
pub const HOSTILE_SPAWNS_PER_PASS: usize = 2;
pub const HOSTILE_CAP: usize = 8;
pub const PASSIVE_CHUNKS_PER_TICK: usize = 4;
pub const PASSIVE_CHUNK_CHANCE: f32 = 0.1;
pub const PASSIVE_GROUP: (i64, i64) = (2, 4);
pub const PASSIVE_AREA_RADIUS: i32 = 3;
pub const PASSIVE_AREA_CAP: usize = 12;
pub const PASSIVE_PLACEMENT_ATTEMPTS: usize = 6;
pub const PASSIVE_SPREAD: i64 = 4;
pub const FORGET_INTERVAL: i64 = 200;
pub const DESPAWN_INTERVAL: i64 = 20;
pub const DESPAWN_INSTANT_DISTANCE: f32 = 128.0;
pub const DESPAWN_IDLE_DISTANCE: f32 = 32.0;
pub const DESPAWN_IDLE_CHANCE: f32 = 1.0 / 40.0;
pub const BURN_INTERVAL: i64 = 20;
pub const BURN_SECONDS: u32 = 8;
pub const BURN_DAMAGE: f32 = 1.0;
pub const SKY_SCAN_HEIGHT: i32 = 128;
const FLOOR_SEARCH_DEPTH: i32 = 32;
const VERTICAL_RANGE: (i64, i64) = (-16, 16);
const EDGE_MARGIN: f32 = 8.0;

#[derive(Resource, Clone, Debug, Default)]
pub struct SpawnRng(pub AiRng);

#[derive(Resource, Default)]
pub struct PassiveSpawned(pub HashSet<(i32, (i32, i32))>);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burning(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    Water,
    Lava,
    Solid,
    Grass,
    Other,
    Unloaded,
}

impl Cell {
    pub fn supports(self) -> bool {
        matches!(self, Self::Solid | Self::Grass)
    }
}

pub type Probe<'a> = &'a dyn Fn(IVec3) -> Cell;

pub fn is_night(time: i64) -> bool {
    (NIGHT_START..NIGHT_END).contains(&time.rem_euclid(24000))
}

pub fn find_feet(probe: Probe, x: i32, z: i32, start_y: i32, depth: i32) -> Option<i32> {
    for y in (start_y - depth..=start_y).rev() {
        let (ground, feet, head) = (probe(IVec3::new(x, y - 1, z)), probe(IVec3::new(x, y, z)), probe(IVec3::new(x, y + 1, z)));
        if [ground, feet, head].contains(&Cell::Unloaded) {
            return None;
        }
        if [ground, feet, head].iter().any(|cell| matches!(cell, Cell::Water | Cell::Lava)) {
            return None;
        }
        if ground.supports() && feet == Cell::Air && head == Cell::Air {
            return Some(y);
        }
    }
    None
}

pub fn sky_open(probe: Probe, from: IVec3, height: i32) -> bool {
    for y in from.y..from.y + height {
        match probe(IVec3::new(from.x, y, from.z)) {
            Cell::Air => {}
            Cell::Unloaded => return true,
            _ => return false,
        }
    }
    true
}

pub fn hostile_site(probe: Probe, x: i32, z: i32, start_y: i32, night: bool) -> Option<IVec3> {
    let feet = find_feet(probe, x, z, start_y, FLOOR_SEARCH_DEPTH)?;
    let dark = night || !sky_open(probe, IVec3::new(x, feet + 2, z), SKY_SCAN_HEIGHT);
    dark.then_some(IVec3::new(x, feet, z))
}

pub fn passive_site(probe: Probe, x: i32, z: i32, start_y: i32, depth: i32) -> Option<IVec3> {
    let feet = find_feet(probe, x, z, start_y, depth)?;
    let grass = probe(IVec3::new(x, feet - 1, z)) == Cell::Grass;
    (grass && sky_open(probe, IVec3::new(x, feet + 2, z), SKY_SCAN_HEIGHT)).then_some(IVec3::new(x, feet, z))
}

pub fn ring_offset(rng: &mut AiRng, min: f32, max: f32) -> (f32, f32) {
    let angle = rng.between(0.0, TAU);
    let radius = rng.between(min, max);
    (angle.cos() * radius, angle.sin() * radius)
}

pub fn far_enough(candidate: Vec3, players: impl IntoIterator<Item = Vec3>, minimum: f32) -> bool {
    players.into_iter().all(|player| player.distance(candidate) >= minimum)
}

pub fn spawn_radius(tick_distance: i32, view_distance: i32) -> Option<f32> {
    let radius = (tick_distance.min(view_distance).max(0) * 16) as f32 - EDGE_MARGIN;
    (radius > MIN_PLAYER_DISTANCE).then_some(radius)
}

pub fn should_despawn(nearest_player: f32, rng: &mut AiRng) -> bool {
    nearest_player > DESPAWN_INSTANT_DISTANCE || (nearest_player > DESPAWN_IDLE_DISTANCE && rng.chance(DESPAWN_IDLE_CHANCE))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BurnStep {
    pub remaining: Option<u32>,
    pub damage: bool,
}

pub fn burn_step(burning: Option<u32>, sunlit: bool, in_water: bool) -> BurnStep {
    if in_water {
        return BurnStep { remaining: None, damage: false };
    }
    if sunlit {
        return BurnStep {
            remaining: Some(BURN_SECONDS),
            damage: true,
        };
    }
    match burning {
        Some(seconds) if seconds > 0 => BurnStep {
            remaining: seconds.checked_sub(1).filter(|&left| left > 0),
            damage: true,
        },
        _ => BurnStep { remaining: None, damage: false },
    }
}

pub struct Terrain<'a> {
    pub level: &'a Level,
    pub blocks: &'a BlockRegistry,
    pub dimension: i32,
    pub air: Option<i32>,
    cache: RefCell<HashMap<i32, Cell>>,
}

impl<'a> Terrain<'a> {
    pub fn new(level: &'a Level, blocks: &'a BlockRegistry, dimension: i32, air: Option<i32>) -> Self {
        Self {
            level,
            blocks,
            dimension,
            air,
            cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn cell(&self, position: IVec3) -> Cell {
        let Some(id) = self.level.get_block(self.dimension, position.x, position.y, position.z, 0) else {
            return Cell::Unloaded;
        };
        if Some(id) == self.air {
            return Cell::Air;
        }
        if let Some(&cell) = self.cache.borrow().get(&id) {
            return cell;
        }
        let cell = self.classify(id, position);
        self.cache.borrow_mut().insert(id, cell);
        cell
    }

    fn classify(&self, id: i32, position: IVec3) -> Cell {
        let identifier = self.blocks.get_permutation(id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
        if identifier.ends_with("water") {
            return Cell::Water;
        }
        if identifier.ends_with("lava") {
            return Cell::Lava;
        }
        if identifier == "minecraft:grass_block" {
            return Cell::Grass;
        }
        if identifier.contains("leaves") {
            return Cell::Other;
        }
        let collision = BlockCollision {
            level: self.level,
            blocks: self.blocks,
            dimension: self.dimension,
            air: self.air,
        };
        match collision.collision_box(position) {
            Some((min, max)) if max.y - min.y >= 0.99 => Cell::Solid,
            _ => Cell::Other,
        }
    }
}

type Observer = (&'static ChunkView, &'static Transform, &'static Gamemode);
type ObserverFilter = (With<Player>, With<Session>, Without<Dead>);

fn observers(views: &Query<Observer, ObserverFilter>) -> Vec<(i32, Vec3, (i32, i32))> {
    views
        .iter()
        .filter(|(_, _, gamemode)| gamemode.visible())
        .filter_map(|(view, transform, _)| {
            let feet = transform.position - Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0);
            Some((view.dimension, feet, view.center?))
        })
        .collect()
}

fn advance(clock: &mut i64, interval: i64) -> bool {
    let due = *clock % interval == 0;
    *clock += 1;
    due
}

fn random_below(rng: &mut AiRng, count: i64) -> i32 {
    rng.between_ticks((0, count - 1)) as i32
}

#[derive(SystemParam)]
pub struct SpawnEnvironment<'w> {
    config: Res<'w, LevelConfig>,
    level: Option<Res<'w, Level>>,
    blocks: Res<'w, BlockRegistry>,
    world_state: Res<'w, WorldState>,
    server: ResMut<'w, ServerState>,
    kinds: Res<'w, ActorRegistry>,
    rng: ResMut<'w, SpawnRng>,
}

fn spawn_kind(kinds: &ActorRegistry, identifier: &str, server: &mut ServerState, commands: &mut Commands, feet: IVec3, yaw: f32) {
    let position = Vec3::new(feet.x as f32 + 0.5, feet.y as f32, feet.z as f32 + 0.5);
    let mut context = SpawnContext::new(server, position, OVERWORLD);
    context.rotation.y = yaw;
    kinds.spawn(identifier, commands, context);
}

pub fn spawn_hostiles(
    environment: SpawnEnvironment,
    views: Query<Observer, ObserverFilter>,
    hostiles: Query<(&Transform, &DimensionId, Has<Dead>), With<Hostile>>,
    mut commands: Commands,
    mut clock: Local<i64>,
) {
    let SpawnEnvironment {
        config,
        level,
        blocks,
        world_state,
        mut server,
        kinds,
        mut rng,
    } = environment;
    let due = advance(&mut clock, HOSTILE_INTERVAL);
    if !due || !world_state.rules.do_mob_spawning || world_state.difficulty == Difficulty::Peaceful {
        return;
    }
    let Some(level) = level else { return };
    let Some(radius) = spawn_radius(config.tick_distance, config.view_distance) else {
        return;
    };
    let players = observers(&views);
    let night = is_night(world_state.time);
    let existing: Vec<Vec3> = hostiles
        .iter()
        .filter(|(_, dimension, dead)| !dead && dimension.0 == OVERWORLD)
        .map(|(transform, ..)| transform.position)
        .collect();
    let range = config.tick_distance.min(config.view_distance).max(0) as f32 * 16.0;
    let terrain = Terrain::new(&level, &blocks, OVERWORLD, blocks.get_block_id("minecraft:air"));
    let probe = |position: IVec3| terrain.cell(position);
    let mut spawned: Vec<Vec3> = Vec::new();

    for &(dimension, feet, _) in &players {
        if dimension != OVERWORLD {
            continue;
        }
        let nearby = |position: &Vec3| (*position - feet).with_y(0.0).length() <= range;
        let mut count = existing.iter().chain(&spawned).filter(|position| nearby(position)).count();
        let mut placed = 0;
        for _ in 0..HOSTILE_ATTEMPTS {
            if count >= HOSTILE_CAP || placed >= HOSTILE_SPAWNS_PER_PASS {
                break;
            }
            let (dx, dz) = ring_offset(&mut rng.0, MIN_PLAYER_DISTANCE, radius);
            let (x, z) = ((feet.x + dx).floor() as i32, (feet.z + dz).floor() as i32);
            let start_y = feet.y as i32 + rng.0.between_ticks(VERTICAL_RANGE) as i32;
            let Some(site) = hostile_site(&probe, x, z, start_y, night) else {
                continue;
            };
            let center = Vec3::new(site.x as f32 + 0.5, site.y as f32, site.z as f32 + 0.5);
            let all_players = players.iter().filter(|(player_dimension, ..)| *player_dimension == OVERWORLD).map(|(_, position, _)| *position);
            if !far_enough(center, all_players, MIN_PLAYER_DISTANCE) {
                continue;
            }
            let yaw = rng.0.between(0.0, 360.0);
            spawn_kind(&kinds, ZOMBIE_IDENTIFIER, &mut server, &mut commands, site, yaw);
            spawned.push(center);
            count += 1;
            placed += 1;
        }
    }
}

pub fn passive_room(populated: &[(i32, i32)], chunk: (i32, i32)) -> bool {
    let within = |other: &(i32, i32), radius: i32| (other.0 - chunk.0).abs() <= radius && (other.1 - chunk.1).abs() <= radius;
    !populated.iter().any(|other| within(other, 0)) && populated.iter().filter(|other| within(other, PASSIVE_AREA_RADIUS)).count() < PASSIVE_AREA_CAP
}

pub fn spawn_passives(
    environment: SpawnEnvironment,
    views: Query<Observer, ObserverFilter>,
    passives: Query<(&Transform, &DimensionId), LivePassive>,
    pending: Res<ActorLoadQueue>,
    mut spawned: ResMut<PassiveSpawned>,
    mut commands: Commands,
    mut clock: Local<i64>,
) {
    let SpawnEnvironment {
        config,
        level,
        blocks,
        world_state,
        mut server,
        kinds,
        mut rng,
    } = environment;
    let Some(level) = level else { return };
    if advance(&mut clock, FORGET_INTERVAL) {
        spawned
            .0
            .retain(|(dimension, (x, z))| level.dimension(*dimension).and_then(|dimension| dimension.get_chunk(*x, *z)).is_some());
    }
    if !world_state.rules.do_mob_spawning || world_state.difficulty == Difficulty::Peaceful {
        return;
    }
    let distance = config.tick_distance.min(config.view_distance).max(0);
    let players = observers(&views);
    let chunks = simulated_chunks(players.iter().map(|(dimension, _, center)| (*dimension, *center)), distance);
    let day = !is_night(world_state.time);
    let terrain = Terrain::new(&level, &blocks, OVERWORLD, blocks.get_block_id("minecraft:air"));
    let probe = |position: IVec3| terrain.cell(position);
    let mut examined = 0;
    let mut populated: Vec<(i32, i32)> = passives
        .iter()
        .filter(|(_, dimension)| dimension.0 == OVERWORLD)
        .map(|(transform, _)| ((transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4))
        .collect();

    for (dimension, (chunk_x, chunk_z)) in chunks {
        if examined >= PASSIVE_CHUNKS_PER_TICK {
            break;
        }
        if dimension != OVERWORLD || spawned.0.contains(&(dimension, (chunk_x, chunk_z))) || pending.is_pending(dimension, chunk_x, chunk_z) {
            continue;
        }
        let Some(chunk) = level.dimension(dimension).and_then(|dimension| dimension.get_chunk(chunk_x, chunk_z)) else {
            continue;
        };
        examined += 1;
        spawned.0.insert((dimension, (chunk_x, chunk_z)));
        if !day || !passive_room(&populated, (chunk_x, chunk_z)) || !rng.0.chance(PASSIVE_CHUNK_CHANCE) {
            continue;
        }
        let top = (i32::from(chunk.highest_non_air_sub_chunk_y_relative()) + 1) * 16 + 1;
        let origin = (chunk_x * 16, chunk_z * 16);
        let base = (0..PASSIVE_PLACEMENT_ATTEMPTS).find_map(|_| {
            let (x, z) = (origin.0 + random_below(&mut rng.0, 16), origin.1 + random_below(&mut rng.0, 16));
            passive_site(&probe, x, z, top, top + 64)
        });
        let Some(base) = base else { continue };
        let size = rng.0.between_ticks(PASSIVE_GROUP);
        for index in 0..size {
            let site = if index == 0 {
                Some(base)
            } else {
                let spread = |rng: &mut AiRng| rng.between_ticks((-PASSIVE_SPREAD, PASSIVE_SPREAD)) as i32;
                let (x, z) = (base.x + spread(&mut rng.0), base.z + spread(&mut rng.0));
                passive_site(&probe, x, z, base.y + 3, 6)
            };
            if let Some(site) = site {
                let yaw = rng.0.between(0.0, 360.0);
                spawn_kind(&kinds, PIG_IDENTIFIER, &mut server, &mut commands, site, yaw);
                populated.push((site.x >> 4, site.z >> 4));
            }
        }
    }
}

pub fn despawn_distant_hostiles(
    mut clock: Local<i64>,
    mut rng: ResMut<SpawnRng>,
    views: Query<Observer, ObserverFilter>,
    hostiles: Query<(Entity, &Transform, &DimensionId), Removable>,
    mut commands: Commands,
) {
    if !advance(&mut clock, DESPAWN_INTERVAL) {
        return;
    }
    let players = observers(&views);
    for (entity, transform, dimension) in &hostiles {
        let nearest = players
            .iter()
            .filter(|(player_dimension, ..)| *player_dimension == dimension.0)
            .map(|(_, position, _)| position.distance(transform.position))
            .min_by(f32::total_cmp);
        if nearest.is_some_and(|distance| should_despawn(distance, &mut rng.0)) {
            commands.entity(entity).insert(Despawn);
        }
    }
}

fn fire_packet(actor: &ActorId, kind: &ActorKind, on_fire: bool) -> BedrockProtocol {
    let base = kind.flags.iter().fold(0i64, |flags, flag| flags | (1i64 << flag.clone() as i64));
    let flags = if on_fire { base | (1i64 << ActorFlags::OnFire as i64) } else { base };
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: vec![DataItem {
                data_item_id: ActorDataIDs::Reserved0,
                data_item_type: DataItemType::Int64(flags),
            }],
            synced_properties: PropertySyncData {
                int_entries_list: vec![],
                float_entries_list: vec![],
            },
            tick: 0,
        }
        .into(),
    )
}

type LivePassive = (With<Passive>, Without<Despawn>);

type Removable = (With<Hostile>, Without<Dead>, Without<Despawn>);

type Burner = (
    Entity,
    &'static ActorId,
    &'static ActorIdentifier,
    &'static Transform,
    &'static DimensionId,
    &'static Viewers,
    Option<&'static Burning>,
);

#[allow(clippy::too_many_arguments)]
pub fn burn_in_daylight(
    mut clock: Local<i64>,
    world_state: Res<WorldState>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    kinds: Res<ActorRegistry>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    burners: Query<Burner, (With<BurnsInDaylight>, Without<Dead>)>,
    mut sessions: Query<&mut Session>,
    mut commands: Commands,
) {
    if !advance(&mut clock, BURN_INTERVAL) {
        return;
    }
    let Some(level) = level else { return };
    let daytime = !is_night(world_state.time) && !world_state.weather.is_raining();
    let air = blocks.get_block_id("minecraft:air");
    for (entity, actor, identifier, transform, dimension, viewers, burning) in &burners {
        let terrain = Terrain::new(&level, &blocks, dimension.0, air);
        let probe = |position: IVec3| terrain.cell(position);
        let feet = transform.position.floor().as_ivec3();
        let sunlit = daytime && dimension.0 == OVERWORLD && sky_open(&probe, feet + IVec3::new(0, 2, 0), SKY_SCAN_HEIGHT);
        let in_water = probe(feet) == Cell::Water;
        let step = burn_step(burning.map(|burning| burning.0), sunlit, in_water);
        if step.damage {
            requests.write(DamageRequest {
                id: ids.allocate(),
                entity,
                amount: BURN_DAMAGE,
                source: DamageSource::Fire,
            });
        }
        match step.remaining {
            Some(seconds) => {
                commands.entity(entity).insert(Burning(seconds));
            }
            None if burning.is_some() => {
                commands.entity(entity).remove::<Burning>();
            }
            None => {}
        }
        if let (true, Some(kind)) = (burning.is_some() != step.remaining.is_some(), kinds.get(identifier.0)) {
            send_to_viewers(viewers, &mut sessions, &fire_packet(actor, kind, step.remaining.is_some()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::mob::{PIG, ZOMBIE};
    use crate::player::health::Health;
    use crate::test_support::{FakeClient, GROUND_TOP, TestServer};
    use glam::Vec2;

    const FLOOR: i32 = GROUND_TOP;

    fn flat(position: IVec3) -> Cell {
        match position.y {
            y if y < FLOOR => Cell::Solid,
            FLOOR => Cell::Grass,
            _ => Cell::Air,
        }
    }

    fn roofed(position: IVec3) -> Cell {
        if position.y == FLOOR + 10 { Cell::Solid } else { flat(position) }
    }

    #[test]
    fn night_covers_dusk_to_dawn_and_wraps() {
        assert!(!is_night(0));
        assert!(!is_night(6000));
        assert!(!is_night(NIGHT_START - 1));
        assert!(is_night(NIGHT_START));
        assert!(is_night(18000));
        assert!(!is_night(NIGHT_END));
        assert!(is_night(24000 + 18000));
    }

    #[test]
    fn floors_need_solid_ground_and_two_air_blocks() {
        assert_eq!(find_feet(&flat, 3, 3, FLOOR + 10, 32), Some(FLOOR + 1));
        assert_eq!(find_feet(&flat, 3, 3, FLOOR - 5, 8), None);
        let pillar = |position: IVec3| if position.y == FLOOR + 2 { Cell::Solid } else { flat(position) };
        assert_eq!(find_feet(&pillar, 0, 0, FLOOR + 10, 32), Some(FLOOR + 3));
        let tight = |position: IVec3| if position.y == FLOOR + 2 { Cell::Solid } else { flat(position) };
        assert_eq!(find_feet(&tight, 0, 0, FLOOR + 1, 4), None);
        let unloaded = |_: IVec3| Cell::Unloaded;
        assert_eq!(find_feet(&unloaded, 0, 0, 10, 8), None);
        let lake = |position: IVec3| if position.y == FLOOR { Cell::Water } else { flat(position) };
        assert_eq!(find_feet(&lake, 0, 0, FLOOR + 5, 8), None);
    }

    #[test]
    fn sky_is_open_until_something_covers_the_column() {
        assert!(sky_open(&flat, IVec3::new(0, FLOOR + 2, 0), SKY_SCAN_HEIGHT));
        assert!(!sky_open(&roofed, IVec3::new(0, FLOOR + 2, 0), SKY_SCAN_HEIGHT));
        assert!(sky_open(&roofed, IVec3::new(0, FLOOR + 11, 0), SKY_SCAN_HEIGHT));
        assert!(sky_open(&roofed, IVec3::new(0, FLOOR + 2, 0), 5));
        let leaves = |position: IVec3| if position.y == FLOOR + 6 { Cell::Other } else { flat(position) };
        assert!(!sky_open(&leaves, IVec3::new(0, FLOOR + 2, 0), SKY_SCAN_HEIGHT));
    }

    #[test]
    fn hostiles_spawn_in_the_open_only_at_night_and_in_the_dark_any_time() {
        assert_eq!(hostile_site(&flat, 4, 4, FLOOR + 8, true), Some(IVec3::new(4, FLOOR + 1, 4)));
        assert_eq!(hostile_site(&flat, 4, 4, FLOOR + 8, false), None);
        let cave = |position: IVec3| if position.y == FLOOR + 3 { Cell::Solid } else { flat(position) };
        assert_eq!(hostile_site(&cave, 4, 4, FLOOR + 2, false), Some(IVec3::new(4, FLOOR + 1, 4)));
        assert_eq!(hostile_site(&roofed, 4, 4, FLOOR + 8, false), Some(IVec3::new(4, FLOOR + 1, 4)));
    }

    #[test]
    fn passives_need_grass_and_open_sky() {
        assert_eq!(passive_site(&flat, 1, 2, FLOOR + 8, 16), Some(IVec3::new(1, FLOOR + 1, 2)));
        let stone = |position: IVec3| if position.y == FLOOR { Cell::Solid } else { flat(position) };
        assert_eq!(passive_site(&stone, 1, 2, FLOOR + 8, 16), None);
        assert_eq!(passive_site(&roofed, 1, 2, FLOOR + 8, 16), None);
    }

    #[test]
    fn passives_need_room_in_the_chunk_and_the_area() {
        assert!(passive_room(&[], (0, 0)));
        assert!(!passive_room(&[(0, 0)], (0, 0)));
        assert!(passive_room(&[(2, 2)], (0, 0)));
        let crowd: Vec<(i32, i32)> = (0..PASSIVE_AREA_CAP as i32).map(|index| (2, index % 3)).collect();
        assert!(!passive_room(&crowd, (0, 0)));
        assert!(passive_room(&crowd, (20, 0)));
    }

    #[test]
    fn water_and_lava_never_hold_a_spawn() {
        let lake = |position: IVec3| if position.y >= FLOOR { Cell::Water } else { flat(position) };
        assert_eq!(find_feet(&lake, 0, 0, FLOOR + 5, 32), None);
        let lava = |position: IVec3| if position.y == FLOOR { Cell::Lava } else { flat(position) };
        assert_eq!(find_feet(&lava, 0, 0, FLOOR + 5, 32), None);
    }

    #[test]
    fn ring_points_stay_between_the_radii() {
        let mut rng = AiRng::new(5);
        for _ in 0..500 {
            let (dx, dz) = ring_offset(&mut rng, 24.0, 56.0);
            let distance = (dx * dx + dz * dz).sqrt();
            assert!((23.99..=56.01).contains(&distance), "{distance}");
        }
    }

    #[test]
    fn spawning_keeps_its_distance_from_every_player() {
        let candidate = Vec3::new(30.0, 4.0, 0.0);
        assert!(far_enough(candidate, [Vec3::ZERO], MIN_PLAYER_DISTANCE));
        assert!(!far_enough(candidate, [Vec3::ZERO, Vec3::new(20.0, 4.0, 0.0)], MIN_PLAYER_DISTANCE));
        assert!(far_enough(candidate, [], MIN_PLAYER_DISTANCE));
    }

    #[test]
    fn the_spawn_radius_needs_room_beyond_the_minimum_distance() {
        assert_eq!(spawn_radius(4, 12), Some(56.0));
        assert_eq!(spawn_radius(4, 2), None);
        assert_eq!(spawn_radius(1, 12), None);
        assert_eq!(spawn_radius(-3, 12), None);
    }

    #[test]
    fn despawning_is_certain_when_far_rare_when_idle_and_never_when_near() {
        let mut rng = AiRng::new(9);
        assert!(should_despawn(DESPAWN_INSTANT_DISTANCE + 1.0, &mut rng));
        assert!((0..1000).all(|_| !should_despawn(DESPAWN_IDLE_DISTANCE - 1.0, &mut rng)));
        let idle = (0..4000).filter(|_| should_despawn(60.0, &mut rng)).count();
        assert!((40..220).contains(&idle), "{idle}");
    }

    #[test]
    fn burning_starts_in_sunlight_lingers_and_stops_in_water() {
        assert_eq!(
            burn_step(None, true, false),
            BurnStep {
                remaining: Some(BURN_SECONDS),
                damage: true
            }
        );
        assert_eq!(burn_step(Some(3), false, false), BurnStep { remaining: Some(2), damage: true });
        assert_eq!(burn_step(Some(1), false, false), BurnStep { remaining: None, damage: true });
        assert_eq!(burn_step(None, false, false), BurnStep { remaining: None, damage: false });
        assert_eq!(burn_step(Some(5), true, true), BurnStep { remaining: None, damage: false });
    }

    fn load_area(server: &mut TestServer, radius: i32) {
        let mut level = server.world_mut().resource_mut::<Level>();
        let dimension = level.dimension_mut(0).unwrap();
        let wanted = ((2 * radius + 1) * (2 * radius + 1)) as usize;
        for x in -radius..=radius {
            for z in -radius..=radius {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.chunk_count() < wanted {
            dimension.tick();
            std::thread::yield_now();
        }
    }

    fn night_server() -> (TestServer, FakeClient) {
        let mut server = TestServer::new();
        let client = server.connect("hunter");
        let world = server.world_mut();
        world.get_mut::<ChunkView>(client.entity).unwrap().radius = 4;
        *world.get_mut::<Gamemode>(client.entity).unwrap() = Gamemode::Creative;
        let mut state = world.resource_mut::<WorldState>();
        state.daylight_cycle = false;
        state.time = 18000;
        world.insert_resource(SpawnRng(AiRng::new(11)));
        load_area(&mut server, 4);
        server.tick(20);
        client.drain(&mut server);
        (server, client)
    }

    fn count<T: Component>(server: &mut TestServer) -> usize {
        server.world_mut().query_filtered::<(), With<T>>().iter(server.world()).count()
    }

    fn hostile_positions(server: &mut TestServer) -> Vec<Vec3> {
        server
            .world_mut()
            .query_filtered::<&Transform, With<Hostile>>()
            .iter(server.world())
            .map(|transform| transform.position)
            .collect()
    }

    fn player_feet(server: &TestServer, client: &FakeClient) -> Vec3 {
        server.world().get::<Transform>(client.entity).unwrap().position - Vec3::new(0.0, crate::player::PLAYER_EYE_HEIGHT, 0.0)
    }

    #[test]
    fn zombies_appear_at_night_outside_the_minimum_distance_and_respect_the_cap() {
        let (mut server, client) = night_server();
        let feet = player_feet(&server, &client);
        let mut first = None;
        for _ in 0..400 {
            server.tick(1);
            let positions = hostile_positions(&mut server);
            if first.is_none() && !positions.is_empty() {
                first = Some(positions);
            }
        }
        let first = first.expect("a zombie spawned at night");
        for position in first {
            assert!(position.distance(feet) >= MIN_PLAYER_DISTANCE - 0.5, "spawned {position} next to {feet}");
            assert!((position.y - (FLOOR + 1) as f32).abs() < 0.5, "spawned off the ground at {position}");
        }
        let total = count::<Hostile>(&mut server);
        assert!(total > 0 && total <= HOSTILE_CAP, "{total} hostiles");
    }

    #[test]
    fn the_cap_stops_a_crowded_player_from_gaining_more_zombies() {
        let (mut server, client) = night_server();
        let feet = player_feet(&server, &client);
        for index in 0..HOSTILE_CAP {
            let context = SpawnContext {
                actor: ActorId {
                    unique_id: 2000 + index as i64,
                    runtime_id: 2000 + index as u64,
                },
                position: feet + Vec3::new(2.0 + index as f32, 0.0, 2.0),
                rotation: Vec2::ZERO,
                velocity: Vec3::ZERO,
                dimension: 0,
            };
            ZOMBIE.spawn_in_world(server.world_mut(), context);
        }
        server.tick(400);
        assert_eq!(count::<Hostile>(&mut server), HOSTILE_CAP);
    }

    #[test]
    fn the_gamerule_difficulty_and_daylight_stop_zombie_spawning() {
        let (mut server, _client) = night_server();
        server.world_mut().resource_mut::<WorldState>().rules.do_mob_spawning = false;
        server.tick(400);
        assert_eq!(count::<Hostile>(&mut server), 0);

        let mut state = *server.world().resource::<WorldState>();
        state.rules.do_mob_spawning = true;
        state.difficulty = Difficulty::Peaceful;
        server.world_mut().insert_resource(state);
        server.tick(400);
        assert_eq!(count::<Hostile>(&mut server), 0);

        let mut state = *server.world().resource::<WorldState>();
        state.difficulty = Difficulty::Normal;
        state.time = 6000;
        server.world_mut().insert_resource(state);
        server.tick(400);
        assert_eq!(count::<Hostile>(&mut server), 0);
    }

    #[test]
    fn pigs_appear_on_grass_in_newly_loaded_chunks_by_day_only() {
        let (mut server, _client) = night_server();
        server.world_mut().resource_mut::<WorldState>().time = 6000;
        server.world_mut().insert_resource(PassiveSpawned::default());
        server.tick(60);
        let pigs = server
            .world_mut()
            .query_filtered::<(&Transform, &crate::actor::storage::ActorIdentifier), ()>()
            .iter(server.world())
            .filter(|(_, identifier)| identifier.0 == PIG_IDENTIFIER)
            .map(|(transform, _)| transform.position)
            .collect::<Vec<_>>();
        assert!(!pigs.is_empty(), "no pigs spawned");
        for position in &pigs {
            assert!((position.y - (FLOOR + 1) as f32).abs() < 0.5, "pig at {position}");
        }
        let tracked = server.world().resource::<PassiveSpawned>().0.len();
        assert!(tracked > 1);
        let before = pigs.len();
        server.tick(60);
        let after = server
            .world_mut()
            .query_filtered::<&crate::actor::storage::ActorIdentifier, ()>()
            .iter(server.world())
            .filter(|identifier| identifier.0 == PIG_IDENTIFIER)
            .count();
        assert_eq!(before, after, "known chunks do not spawn again");
    }

    #[test]
    fn nothing_passive_spawns_at_night() {
        let (mut server, _client) = night_server();
        server.tick(60);
        let pigs = server
            .world_mut()
            .query_filtered::<&crate::actor::storage::ActorIdentifier, ()>()
            .iter(server.world())
            .filter(|identifier| identifier.0 == PIG_IDENTIFIER)
            .count();
        assert_eq!(pigs, 0);
    }

    fn zombie_at(server: &mut TestServer, id: i64, position: Vec3) -> Entity {
        let context = SpawnContext {
            actor: ActorId { unique_id: id, runtime_id: id as u64 },
            position,
            rotation: Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: 0,
        };
        ZOMBIE.spawn_in_world(server.world_mut(), context)
    }

    #[test]
    fn far_zombies_despawn() {
        let (mut server, _client) = night_server();
        server.world_mut().resource_mut::<WorldState>().rules.do_mob_spawning = false;
        let far = zombie_at(&mut server, 3000, Vec3::new(400.5, 4.0, 0.5));
        let near = zombie_at(&mut server, 3001, Vec3::new(6.5, 4.0, 6.5));
        server.tick(DESPAWN_INTERVAL as usize + 2);
        assert!(server.world().get_entity(far).is_err());
        assert!(server.world().get_entity(near).is_ok());
    }

    fn daylight_server() -> (TestServer, FakeClient) {
        let (mut server, client) = night_server();
        let mut state = server.world_mut().resource_mut::<WorldState>();
        state.time = 6000;
        state.rules.do_mob_spawning = false;
        server.world_mut().insert_resource(crate::actor::ai::BrainBudget(0));
        (server, client)
    }

    fn health_of(server: &TestServer, entity: Entity) -> f32 {
        server.world().get::<Health>(entity).unwrap().current()
    }

    #[test]
    fn zombies_burn_in_daylight_and_viewers_see_the_fire() {
        let (mut server, client) = daylight_server();
        let zombie = zombie_at(&mut server, 3100, Vec3::new(6.5, 4.0, 6.5));
        server.tick(BURN_INTERVAL as usize * 2);
        assert!(health_of(&server, zombie) < 20.0);
        assert!(server.world().get::<Burning>(zombie).is_some());
        let sets_fire = client.drain(&mut server).iter().any(|packet| {
            matches!(packet, BedrockProtocol::SetActorDataPacket(packet) if packet.target_runtime_id.0 == 3100
                && packet.actor_data.iter().any(|item| matches!(item.data_item_type, DataItemType::Int64(flags) if flags & (1 << ActorFlags::OnFire as i64) != 0)))
        });
        assert!(sets_fire);
    }

    #[test]
    fn zombies_do_not_burn_at_night_under_cover_or_in_water() {
        let (mut server, _client) = daylight_server();
        let covered = zombie_at(&mut server, 3200, Vec3::new(6.5, 4.0, 6.5));
        let wet = zombie_at(&mut server, 3201, Vec3::new(10.5, 4.0, 10.5));
        let stone = server.block_id("minecraft:stone");
        let water = server.block_id("minecraft:water");
        let mut level = server.world_mut().resource_mut::<Level>();
        let overworld = level.dimension_mut(0).unwrap();
        overworld.set_block(6, 9, 6, 0, stone);
        overworld.set_block(10, 4, 10, 0, water);
        server.tick(BURN_INTERVAL as usize * 3);
        assert_eq!(health_of(&server, covered), 20.0);
        assert_eq!(health_of(&server, wet), 20.0);

        let open = zombie_at(&mut server, 3202, Vec3::new(12.5, 4.0, 6.5));
        server.world_mut().resource_mut::<WorldState>().time = 18000;
        server.tick(BURN_INTERVAL as usize * 3);
        assert_eq!(health_of(&server, open), 20.0);
    }

    #[test]
    fn extinguishing_in_water_removes_the_flames() {
        let (mut server, _client) = daylight_server();
        let zombie = zombie_at(&mut server, 3300, Vec3::new(6.5, 4.0, 6.5));
        server.tick(BURN_INTERVAL as usize * 2);
        assert!(server.world().get::<Burning>(zombie).is_some());
        let water = server.block_id("minecraft:water");
        server.world_mut().resource_mut::<Level>().dimension_mut(0).unwrap().set_block(6, 4, 6, 0, water);
        server.tick(BURN_INTERVAL as usize * 2);
        assert!(server.world().get::<Burning>(zombie).is_none());
    }

    #[test]
    fn pigs_do_not_burn() {
        let (mut server, _client) = daylight_server();
        let context = SpawnContext {
            actor: ActorId { unique_id: 3400, runtime_id: 3400 },
            position: Vec3::new(6.5, 4.0, 6.5),
            rotation: Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: 0,
        };
        let pig = PIG.spawn_in_world(server.world_mut(), context);
        server.tick(BURN_INTERVAL as usize * 3);
        assert_eq!(health_of(&server, pig), 10.0);
    }

    #[test]
    fn terrain_classifies_blocks_from_the_level() {
        let server = TestServer::new();
        let blocks = server.world().resource::<BlockRegistry>();
        let terrain = Terrain::new(server.level(), blocks, 0, blocks.get_block_id("minecraft:air"));
        assert_eq!(terrain.cell(IVec3::new(2, FLOOR, 2)), Cell::Grass);
        assert_eq!(terrain.cell(IVec3::new(2, FLOOR - 1, 2)), Cell::Solid);
        assert_eq!(terrain.cell(IVec3::new(2, FLOOR + 1, 2)), Cell::Air);
        assert_eq!(terrain.cell(IVec3::new(500, FLOOR, 2)), Cell::Unloaded);
    }
}
