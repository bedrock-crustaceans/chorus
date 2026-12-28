use crate::actor::kind::ActorRegistry;
use crate::actor::viewers::Despawn;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::Dimension;
use crate::level::{Dimensions, levels};
use crate::player::health::Dead;
use bevy_ecs::prelude::{Component, Entity, IntoScheduleConfigs, Local, QueryState, Res, Resource, Without, World};
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::system::ScheduleSystem;
use chorus_level::storage::EntitiesResult;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};
use tracing::error;

pub type SaveActor = fn(&World, Entity) -> Option<nbtx::Value>;
pub type LoadActor = fn(&mut World, &nbtx::Value, DimensionId) -> Option<Entity>;

#[derive(Component, Clone, Copy, Debug)]
pub struct ActorIdentifier(pub &'static str);

#[derive(Resource, Default)]
struct StoredActorChunks(HashMap<ActorChunk, Vec<i64>>);

#[derive(Resource, Default)]
pub struct DeferredActorSaves(HashMap<ActorChunk, bool>);

impl DeferredActorSaves {
    fn add(&mut self, chunk: ActorChunk, despawn: bool) {
        *self.0.entry(chunk).or_default() |= despawn;
    }

    fn is_despawning(&self, chunk: &ActorChunk) -> bool {
        self.0.get(chunk).copied().unwrap_or(false)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn take_ready(&mut self, loads: &ActorLoads) -> (HashSet<ActorChunk>, HashSet<ActorChunk>) {
        let (mut despawn, mut keep) = (HashSet::new(), HashSet::new());
        self.0.retain(|chunk, with_despawn| {
            if loads.pending.contains(chunk) {
                return true;
            }
            if *with_despawn {
                despawn.insert(*chunk)
            } else {
                keep.insert(*chunk)
            };
            false
        });
        (despawn, keep)
    }
}

fn identifier(nbt: &nbtx::Value) -> Option<String> {
    match nbt {
        nbtx::Value::Compound(tag) => match tag.get("identifier".as_bytes()) {
            Some(nbtx::Value::String(identifier)) => Some(identifier.to_string()),
            _ => None,
        },
        _ => None,
    }
}

pub const ACTOR_LOADS_PER_TICK: usize = 24;

type ActorChunk = (DimensionId, i32, i32);
type SavedActor = (Entity, &'static str, i64, ActorChunk);
type ActorQuery = (Entity, &'static ActorIdentifier, &'static ActorId, &'static Transform, &'static DimensionId);
pub type ActorScan = QueryState<ActorQuery, Without<Despawn>>;

#[derive(Resource, Default)]
pub struct ActorLoadQueue {
    queue: VecDeque<ActorChunk>,
    queued: HashSet<ActorChunk>,
}

impl ActorLoadQueue {
    pub fn push(&mut self, chunk: ActorChunk) {
        if self.queued.insert(chunk) {
            self.queue.push_back(chunk);
        }
    }

    pub fn is_pending(&self, dimension: DimensionId, x: i32, z: i32) -> bool {
        self.queued.contains(&(dimension, x, z))
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    fn take(&mut self, limit: usize) -> Vec<ActorChunk> {
        let count = limit.min(self.queue.len());
        let taken: Vec<ActorChunk> = self.queue.drain(..count).collect();
        for chunk in &taken {
            self.queued.remove(chunk);
        }
        taken
    }
}

#[derive(Resource)]
pub struct ActorLoads {
    pending: HashSet<ActorChunk>,
    sink: Sender<EntitiesResult>,
    replies: Receiver<EntitiesResult>,
}

impl Default for ActorLoads {
    fn default() -> Self {
        let (sink, replies) = unbounded();
        Self {
            pending: HashSet::new(),
            sink,
            replies,
        }
    }
}

impl ActorLoads {
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

const FINISH_LOADS_TIMEOUT: Duration = Duration::from_secs(10);

pub fn has_available_chunks(level: Option<Dimensions>, queue: Option<Res<ActorLoadQueue>>, loads: Option<Res<ActorLoads>>) -> bool {
    queue.is_some_and(|queue| !queue.is_empty()) || loads.is_some_and(|loads| !loads.is_empty()) || level.is_some_and(|level| level.iter().any(Dimension::has_available))
}

pub fn has_unloaded_chunks(level: Option<Dimensions>, deferred: Option<Res<DeferredActorSaves>>) -> bool {
    deferred.is_some_and(|deferred| !deferred.is_empty()) || level.is_some_and(|level| level.iter().any(Dimension::has_unloaded))
}

pub fn load_chunk_actors(world: &mut World) {
    world.init_resource::<StoredActorChunks>();
    world.init_resource::<ActorLoadQueue>();
    world.init_resource::<ActorLoads>();
    world.init_resource::<DeferredActorSaves>();
    let Some(storage) = levels::default_level(world).storage().cloned() else { return };
    let available: Vec<ActorChunk> = world
        .query::<&mut Dimension>()
        .iter_mut(world)
        .flat_map(|mut dimension| {
            let id = dimension.id();
            dimension.take_available().into_iter().map(move |(x, z)| (id, x, z))
        })
        .collect();

    let mut queue = world.resource_mut::<ActorLoadQueue>();
    for chunk in available {
        queue.push(chunk);
    }
    let batch = queue.take(ACTOR_LOADS_PER_TICK);

    for chunk @ (dimension_id, x, z) in batch {
        let Some(dimension) = DimensionType::from_id(dimension_id.0) else { continue };
        let still_loaded = levels::dimension(world, dimension_id).is_some_and(|dimension| dimension.get_chunk(x, z).is_some());
        if !still_loaded {
            continue;
        }
        let mut loads = world.resource_mut::<ActorLoads>();
        if loads.pending.insert(chunk) {
            storage.request_entities(dimension, x, z, loads.sink.clone());
        }
    }
    spawn_loaded_actors(world);
}

fn spawn_loaded_actors(world: &mut World) {
    let replies: Vec<EntitiesResult> = world.resource::<ActorLoads>().replies.try_iter().collect();
    for (dimension, x, z, loaded) in replies {
        let dimension_id = DimensionId(dimension.id());
        let chunk = (dimension_id, x, z);
        world.resource_mut::<ActorLoads>().pending.remove(&chunk);
        let stored = match loaded {
            Ok(stored) => stored,
            Err(err) => {
                error!("failed to load the actors of chunk ({x}, {z}) in {}: {err}", dimension.name());
                continue;
            }
        };
        let still_loaded = levels::dimension(world, dimension_id).is_some_and(|dimension| dimension.get_chunk(x, z).is_some());
        if !still_loaded {
            continue;
        }
        if world.resource::<DeferredActorSaves>().is_despawning(&chunk) {
            world.resource_mut::<ActorLoadQueue>().push(chunk);
            continue;
        }
        if !stored.ids.is_empty() {
            world.resource_mut::<StoredActorChunks>().0.entry(chunk).or_insert(stored.ids);
        }
        for nbt in stored.entities {
            let load = identifier(&nbt).and_then(|identifier| world.resource::<ActorRegistry>().get(identifier.as_str()).map(|kind| kind.load));
            if let Some(load) = load {
                load(world, &nbt, dimension_id);
            }
        }
    }
}

pub fn finish_actor_loads(world: &mut World) {
    world.init_resource::<DeferredActorSaves>();
    world.init_resource::<StoredActorChunks>();
    world.init_resource::<ActorLoadQueue>();
    if world.get_resource::<ActorLoads>().is_none_or(ActorLoads::is_empty) {
        return;
    }
    let started = Instant::now();
    loop {
        spawn_loaded_actors(world);
        if world.resource::<ActorLoads>().is_empty() {
            return;
        }
        if started.elapsed() > FINISH_LOADS_TIMEOUT {
            error!("gave up waiting for the actors of {} chunks before saving", world.resource::<ActorLoads>().pending.len());
            return;
        }
        let Some(storage) = levels::default_storage_mut(world) else { return };
        let deadline = Instant::now() + Duration::from_millis(1);
        storage.drive_requests(deadline);
        if !storage.has_work() {
            std::thread::yield_now();
        }
    }
}

fn save_actors(world: &mut World, scan: &mut ActorScan, only: Option<&HashSet<ActorChunk>>, despawn: bool) {
    world.init_resource::<StoredActorChunks>();
    world.init_resource::<ActorLoads>();
    world.init_resource::<DeferredActorSaves>();
    let Some(storage) = levels::default_level(world).storage().cloned() else { return };

    let blocked: HashSet<ActorChunk> = world
        .resource::<ActorLoads>()
        .pending
        .iter()
        .filter(|chunk| only.is_none_or(|only| only.contains(chunk)))
        .copied()
        .collect();
    if !blocked.is_empty() {
        let mut deferred = world.resource_mut::<DeferredActorSaves>();
        for chunk in &blocked {
            deferred.add(*chunk, despawn);
        }
    }
    let selected = |chunk: &ActorChunk| only.is_none_or(|only| only.contains(chunk)) && !blocked.contains(chunk);

    let actors: Vec<SavedActor> = scan
        .iter(world)
        .filter_map(|(entity, kind, actor, transform, dimension)| {
            let chunk = (*dimension, (transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
            selected(&chunk).then_some((entity, kind.0, actor.unique_id, chunk))
        })
        .collect();

    let mut chunks: HashMap<ActorChunk, Vec<(i64, nbtx::Value)>> = HashMap::new();
    for &(entity, kind, unique_id, chunk) in &actors {
        if world.get::<Dead>(entity).is_some() {
            continue;
        }
        let save = world.resource::<ActorRegistry>().get(kind).map(|kind| kind.save);
        if let Some(nbt) = save.and_then(|save| save(world, entity)) {
            chunks.entry(chunk).or_default().push((unique_id, nbt));
        }
    }
    let emptied: Vec<ActorChunk> = world
        .resource::<StoredActorChunks>()
        .0
        .keys()
        .filter(|chunk| !chunks.contains_key(chunk) && selected(chunk))
        .copied()
        .collect();
    for chunk in emptied {
        chunks.entry(chunk).or_default();
    }

    let saved_ids: HashSet<i64> = chunks.values().flatten().map(|(id, _)| *id).collect();
    for (chunk @ (dimension, x, z), entities) in &chunks {
        let Some(dimension_type) = DimensionType::from_id(dimension.0) else { continue };
        let stored = &mut world.resource_mut::<StoredActorChunks>().0;
        let previous = stored.remove(chunk).unwrap_or_default();
        if let Err(err) = storage.save_entities(dimension_type, *x, *z, entities, &saved_ids, &previous) {
            error!("failed to save the actors of chunk ({x}, {z}) in {}: {err}", dimension_type.name());
            if !previous.is_empty() && !despawn {
                stored.insert(*chunk, previous);
            }
            continue;
        }
        if !entities.is_empty() && !despawn {
            stored.insert(*chunk, entities.iter().map(|(id, _)| *id).collect());
        }
    }
    if despawn {
        for (entity, ..) in actors {
            world.entity_mut(entity).insert(Despawn);
        }
    }
}

pub fn save_unloaded_chunk_actors(world: &mut World, mut scan: Local<Option<ActorScan>>) {
    world.init_resource::<ActorLoads>();
    world.init_resource::<DeferredActorSaves>();
    let unloaded: Vec<ActorChunk> = world
        .query::<&mut Dimension>()
        .iter_mut(world)
        .flat_map(|mut dimension| {
            let id = dimension.id();
            dimension.take_unloaded().into_iter().map(move |(x, z)| (id, x, z))
        })
        .collect();
    let mut deferred = world.resource_mut::<DeferredActorSaves>();
    for chunk in unloaded {
        deferred.add(chunk, true);
    }
    let (despawn, keep) = world.resource_scope(|world, mut deferred: bevy_ecs::world::Mut<DeferredActorSaves>| deferred.take_ready(world.resource::<ActorLoads>()));
    let scan = scan.get_or_insert_with(|| QueryState::new(world));
    for (chunks, despawn) in [(despawn, true), (keep, false)] {
        if !chunks.is_empty() {
            save_actors(world, scan, Some(&chunks), despawn);
        }
    }
}

pub fn chunk_actor_systems() -> ScheduleConfigs<ScheduleSystem> {
    (save_unloaded_chunk_actors.run_if(has_unloaded_chunks), load_chunk_actors.run_if(has_available_chunks)).chain()
}

pub fn save_all_actors(world: &mut World) {
    let mut scan = ActorScan::new(world);
    save_actors(world, &mut scan, None, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::kind::ActorKind;
    use crate::actor::kind::SpawnContext;
    use crate::level::{DefaultLevel, InLevel, Level, levels};
    use crate::registry::block_registry::BlockRegistry;
    use crate::server::ServerState;
    use crate::worldgen::void::VoidGenerator;
    use bevy_ecs::prelude::With;
    use bevy_ecs::schedule::Schedule;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_vanilla_data::VanillaBlocks;
    use glam::{Vec2, Vec3};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    const MOB: ActorKind = ActorKind::new("test:mob", 0.9, 0.9).physics(0.08, 0.02).mob(0.25, 0.0).health(10.0);

    fn overworld(world: &mut World) -> bevy_ecs::world::Mut<'_, Dimension> {
        levels::dimension_mut(world, DimensionId(0)).expect("overworld dimension not initialised")
    }

    fn load(world: &mut World, x: i32, z: i32) {
        overworld(world).request_chunk(x, z);
        while overworld(world).get_chunk(x, z).is_none() {
            levels::default_storage_mut(world).unwrap().drive_requests(Instant::now() + Duration::from_millis(1));
            overworld(world).tick();
            std::thread::yield_now();
        }
    }

    fn pig(world: &mut World, id: i64) -> Entity {
        MOB.spawn_in_world(
            world,
            SpawnContext {
                actor: ActorId { unique_id: id, runtime_id: id as u64 },
                position: Vec3::new(20.5, 64.0, -3.25),
                rotation: Vec2::ZERO,
                velocity: Vec3::ZERO,
                dimension: DimensionId(0),
            },
        )
    }

    fn unload(world: &mut World, x: i32, z: i32) {
        overworld(world).unload_candidates(&mut HashSet::from([(x, z)]), |_, _| false, 8, &mut Default::default());
        world.run_system_once(save_unloaded_chunk_actors).unwrap();
        let despawned: Vec<Entity> = world.query_filtered::<Entity, With<Despawn>>().iter(world).collect();
        for entity in despawned {
            world.despawn(entity);
        }
    }

    fn stored(world: &mut World, x: i32, z: i32) -> Vec<nbtx::Value> {
        levels::default_storage_mut(world).unwrap().load_entities(DimensionType::Overworld, x, z).unwrap()
    }

    fn world_with_level(name: &str) -> (World, PathBuf) {
        bevy_tasks::ComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::IoTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let directory = std::env::temp_dir().join(format!("chorus_actor_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut world = World::new();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(ServerState::new());
        let mut kinds = ActorRegistry::default();
        kinds.register(MOB);
        world.insert_resource(kinds);
        let (level, _) = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let air_id = world.resource::<BlockRegistry>().air().raw();
        let level = {
            let level = world.spawn(level).id();
            world.insert_resource(DefaultLevel(level));
            level
        };
        world.spawn((
            Dimension::new(
                DimensionType::Overworld,
                VoidGenerator {
                    biome: 1,
                    air_id,
                    min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                    sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
                },
            ),
            InLevel(level),
        ));
        load(&mut world, 1, -1);
        (world, directory)
    }

    #[test]
    fn a_save_while_actors_are_loading_is_deferred_until_they_land_and_keeps_them() {
        let (mut world, directory) = world_with_level("pending");
        let first = pig(&mut world, 7);
        save_all_actors(&mut world);
        world.despawn(first);
        world.resource_mut::<StoredActorChunks>().0.clear();
        world.init_resource::<DeferredActorSaves>();
        world.init_resource::<ActorLoadQueue>();
        world.resource_mut::<ActorLoadQueue>().push((DimensionId(0), 1, -1));
        world.run_system_once(load_chunk_actors).unwrap();
        assert!(!world.resource::<ActorLoads>().is_empty());

        save_all_actors(&mut world);

        assert!(!world.resource::<DeferredActorSaves>().is_empty());
        assert_eq!(world.query::<&ActorId>().iter(&world).count(), 0);
        assert!(
            levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap().len() == 1,
            "the stored actor is untouched"
        );
        let started = Instant::now();
        while !world.resource::<DeferredActorSaves>().is_empty() || !world.resource::<ActorLoads>().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "the actor load never answered");
            levels::default_storage_mut(&mut world).unwrap().drive_requests(Instant::now() + Duration::from_millis(1));
            world.run_system_once(load_chunk_actors).unwrap();
            world.run_system_once(save_unloaded_chunk_actors).unwrap();
        }
        assert_eq!(world.query::<&ActorId>().iter(&world).count(), 1);
        assert_eq!(levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn actors_whose_load_lands_after_their_chunk_unloaded_stay_stored() {
        let (mut world, directory) = world_with_level("late");
        let first = pig(&mut world, 7);
        save_all_actors(&mut world);
        world.despawn(first);
        world.resource_mut::<StoredActorChunks>().0.clear();
        world.init_resource::<ActorLoadQueue>();
        world.resource_mut::<ActorLoadQueue>().push((DimensionId(0), 1, -1));
        world.run_system_once(load_chunk_actors).unwrap();
        overworld(&mut world).unload_candidates(&mut HashSet::from([(1, -1)]), |_, _| false, 8, &mut Default::default());
        assert!(levels::dimension(&world, DimensionId(0)).unwrap().get_chunk(1, -1).is_none());

        let started = Instant::now();
        while !world.resource::<ActorLoads>().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "the actor load never answered");
            levels::default_storage_mut(&mut world).unwrap().drive_requests(Instant::now() + Duration::from_millis(1));
            world.run_system_once(load_chunk_actors).unwrap();
        }
        save_all_actors(&mut world);

        assert_eq!(world.query::<&ActorId>().iter(&world).count(), 0);
        assert_eq!(levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_full_save_keeps_the_actors_of_unloaded_chunks() {
        let (mut world, directory) = world_with_level("unloaded");
        pig(&mut world, 7);
        unload(&mut world, 1, -1);
        assert_eq!(stored(&mut world, 1, -1).len(), 1);

        save_all_actors(&mut world);

        assert_eq!(stored(&mut world, 1, -1).len(), 1);
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn dead_actors_are_not_saved() {
        let (mut world, directory) = world_with_level("dead");
        pig(&mut world, 7);
        let dying = pig(&mut world, 8);
        world.entity_mut(dying).insert(Dead);
        save_all_actors(&mut world);
        assert_eq!(levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_chunk_unloaded_and_loaded_again_in_one_tick_keeps_one_copy_of_its_actors() {
        let (mut world, directory) = world_with_level("reload");
        pig(&mut world, 7);
        save_all_actors(&mut world);

        overworld(&mut world).unload_candidates(&mut HashSet::from([(1, -1)]), |_, _| false, 8, &mut Default::default());
        load(&mut world, 1, -1);
        let dimension = overworld(&mut world);
        assert!(dimension.has_available() && dimension.has_unloaded());

        let mut schedule = Schedule::default();
        schedule.add_systems(chunk_actor_systems());
        schedule.run(&mut world);
        let started = Instant::now();
        while !world.resource::<ActorLoads>().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "the actor load never answered");
            levels::default_storage_mut(&mut world).unwrap().drive_requests(Instant::now() + Duration::from_millis(1));
            schedule.run(&mut world);
        }

        let live = world.query_filtered::<&ActorId, Without<Despawn>>().iter(&world).count();
        assert_eq!(live, 1);
        assert_eq!(levels::default_storage_mut(&mut world).unwrap().load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }
}
