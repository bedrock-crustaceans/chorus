use crate::actor::ai::AiRng;
use crate::actor::hostile::Hostile;
use crate::actor::kind::{ActorRegistry, SpawnContext};
use crate::actor::mob::Passive;
use crate::actor::storage::ActorLoadQueue;
use crate::actor::vanilla::{PIG_IDENTIFIER, ZOMBIE_IDENTIFIER};
use crate::actor::viewers::Despawn;
use crate::core::config::LevelConfig;
use crate::entity::components::transform::Transform;
use crate::level::world_state::Difficulty;
use crate::level::{DimensionAccess, DimensionId, Dimensions, LevelStates};
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks};
use crate::server::ServerState;
use crate::world::tick_area::ticking_chunks;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Has, IntoScheduleConfigs, Local, Query, Res, ResMut, With, Without};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::f32::consts::TAU;

pub use chorus_game::actor::spawning::*;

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
pub const SPAWN_DARKNESS: u8 = 8;
pub const THUNDER_SKY_DARKEN: u8 = 10;
const FLOOR_SEARCH_DEPTH: i32 = 32;
const VERTICAL_RANGE: (i64, i64) = (-16, 16);
const EDGE_MARGIN: f32 = 8.0;

/// Natural hostile and passive mob spawning. Disable it to switch spawning off for good; the `do_mob_spawning`
/// game rule stays the runtime switch.
pub struct MobSpawningPlugin;

impl Plugin for MobSpawningPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Blocks, (spawn_hostiles, spawn_passives).in_set(BlockStage::Spawn));
    }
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

pub fn hostile_site(probe: Probe, brightness: &dyn Fn(IVec3) -> Option<u8>, x: i32, z: i32, start_y: i32, night: bool) -> Option<IVec3> {
    let feet = IVec3::new(x, find_feet(probe, x, z, start_y, FLOOR_SEARCH_DEPTH)?, z);
    let dark = match brightness(feet) {
        Some(brightness) => brightness < SPAWN_DARKNESS,
        None => night || !sky_open(probe, feet + IVec3::new(0, 2, 0), SKY_SCAN_HEIGHT),
    };
    dark.then_some(feet)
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

pub fn spawn_radius(tick_distance: i32) -> Option<f32> {
    let radius = (tick_distance.max(0) * 16) as f32 - EDGE_MARGIN;
    (radius > MIN_PLAYER_DISTANCE).then_some(radius)
}

fn random_below(rng: &mut AiRng, count: i64) -> i32 {
    rng.between_ticks((0, count - 1)) as i32
}

#[derive(SystemParam)]
pub struct SpawnEnvironment<'w, 's> {
    config: Res<'w, LevelConfig>,
    level: Option<Dimensions<'w, 's>>,
    blocks: Res<'w, BlockRegistry>,
    states: LevelStates<'w, 's>,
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
        states,
        mut server,
        kinds,
        mut rng,
    } = environment;
    let due = advance(&mut clock, HOSTILE_INTERVAL);
    let Some(world_state) = states.state(OVERWORLD) else { return };
    if !due || !world_state.rules.do_mob_spawning || world_state.difficulty == Difficulty::Peaceful {
        return;
    }
    let Some(level) = level else { return };
    let Some(radius) = spawn_radius(config.tick_distance) else {
        return;
    };
    let players = observers(&views);
    let night = is_night(world_state.time);
    let existing: Vec<Vec3> = hostiles
        .iter()
        .filter(|(_, dimension, dead)| !dead && **dimension == OVERWORLD)
        .map(|(transform, ..)| transform.position)
        .collect();
    let range = config.tick_distance.max(0) as f32 * 16.0;
    let terrain = Terrain::new(&level, &blocks, OVERWORLD, Some(blocks.air()));
    let probe = |position: IVec3| terrain.cell(position);
    let thundering = world_state.weather.is_thundering();
    let brightness = |position: IVec3| {
        let dimension = level.dimension(OVERWORLD)?;
        if thundering {
            dimension.raw_brightness_with_darken(position, THUNDER_SKY_DARKEN)
        } else {
            dimension.raw_brightness(position)
        }
    };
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
            let Some(site) = hostile_site(&probe, &brightness, x, z, start_y, night) else {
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
        states,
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
    let Some(world_state) = states.state(OVERWORLD) else { return };
    if !world_state.rules.do_mob_spawning || world_state.difficulty == Difficulty::Peaceful {
        return;
    }
    let distance = config.tick_distance;
    let players = observers(&views);
    let chunks = ticking_chunks(players.iter().map(|(dimension, _, center)| (*dimension, *center)), distance);
    let day = !is_night(world_state.time);
    let terrain = Terrain::new(&level, &blocks, OVERWORLD, Some(blocks.air()));
    let probe = |position: IVec3| terrain.cell(position);
    let mut examined = 0;
    let mut populated: Vec<(i32, i32)> = passives
        .iter()
        .filter(|(_, dimension)| **dimension == OVERWORLD)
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
        if !day || !passive_room(&populated, (chunk_x, chunk_z)) {
            continue;
        }
        spawned.0.insert((dimension, (chunk_x, chunk_z)));
        if !rng.0.chance(PASSIVE_CHUNK_CHANCE) {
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

type LivePassive = (With<Passive>, Without<Despawn>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::world_state::WorldState;
    use crate::level::{DefaultLevel, Level};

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
    fn passives_need_room_in_the_chunk_and_the_area() {
        assert!(passive_room(&[], (0, 0)));
        assert!(!passive_room(&[(0, 0)], (0, 0)));
        assert!(passive_room(&[(2, 2)], (0, 0)));
        let crowd: Vec<(i32, i32)> = (0..PASSIVE_AREA_CAP as i32).map(|index| (2, index % 3)).collect();
        assert!(!passive_room(&crowd, (0, 0)));
        assert!(passive_room(&crowd, (20, 0)));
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
        assert_eq!(spawn_radius(4), Some(56.0));
        assert_eq!(spawn_radius(1), None);
        assert_eq!(spawn_radius(-3), None);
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
    fn peaceful_removes_every_hostile() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(SpawnRng(AiRng::new(1)));
        let level = world
            .spawn((
                Level::in_memory("test", 0),
                WorldState {
                    difficulty: Difficulty::Peaceful,
                    ..WorldState::default()
                },
            ))
            .id();
        world.insert_resource(DefaultLevel(level));
        let zombie = world.spawn((Hostile, Transform::at(Vec3::ZERO), DimensionId(0))).id();
        world.run_system_once(despawn_distant_hostiles).unwrap();
        assert!(world.get::<Despawn>(zombie).is_some());
    }

    #[test]
    fn peaceful_keeps_persistent_hostiles() {
        use crate::actor::ticking::Persistent;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(SpawnRng(AiRng::new(1)));
        let level = world
            .spawn((
                Level::in_memory("test", 0),
                WorldState {
                    difficulty: Difficulty::Peaceful,
                    ..WorldState::default()
                },
            ))
            .id();
        world.insert_resource(DefaultLevel(level));
        let zombie = world.spawn((Hostile, Persistent, Transform::at(Vec3::ZERO), DimensionId(0))).id();
        world.run_system_once(despawn_distant_hostiles).unwrap();
        assert!(world.get::<Despawn>(zombie).is_none());
    }
}
