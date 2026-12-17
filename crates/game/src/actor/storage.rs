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
use std::collections::{HashMap, HashSet, VecDeque};
use tracing::error;

pub type SaveActor = fn(&World, Entity) -> Option<nbtx::Value>;
pub type LoadActor = fn(&mut World, &nbtx::Value, DimensionId) -> Option<Entity>;

#[derive(Component, Clone, Copy, Debug)]
pub struct ActorIdentifier(pub &'static str);

#[derive(Resource, Default)]
struct StoredActorChunks(HashSet<ActorChunk>);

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

pub fn has_available_chunks(level: Option<Dimensions>, queue: Option<Res<ActorLoadQueue>>) -> bool {
    queue.is_some_and(|queue| !queue.is_empty()) || level.is_some_and(|level| level.iter().any(Dimension::has_available))
}

pub fn has_unloaded_chunks(level: Option<Dimensions>) -> bool {
    level.is_some_and(|level| level.iter().any(Dimension::has_unloaded))
}

pub fn load_chunk_actors(world: &mut World) {
    world.init_resource::<StoredActorChunks>();
    world.init_resource::<ActorLoadQueue>();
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

    for (dimension_id, x, z) in batch {
        let Some(dimension) = DimensionType::from_id(dimension_id.0) else { continue };
        let still_loaded = levels::dimension(world, dimension_id).is_some_and(|dimension| dimension.get_chunk(x, z).is_some());
        if !still_loaded {
            continue;
        }
        let entities = match storage.load_entities(dimension, x, z) {
            Ok(entities) => entities,
            Err(err) => {
                error!("failed to load the actors of chunk ({x}, {z}) in {}: {err}", dimension.name());
                continue;
            }
        };
        if entities.is_empty() {
            continue;
        }
        world.resource_mut::<StoredActorChunks>().0.insert((dimension_id, x, z));
        for nbt in entities {
            let load = identifier(&nbt).and_then(|identifier| world.resource::<ActorRegistry>().get(identifier.as_str()).map(|kind| kind.load));
            if let Some(load) = load {
                load(world, &nbt, dimension_id);
            }
        }
    }
}

fn save_actors(world: &mut World, scan: &mut ActorScan, only: Option<&HashSet<ActorChunk>>, despawn: bool) {
    world.init_resource::<StoredActorChunks>();
    let Some(storage) = levels::default_level(world).storage().cloned() else {
        return;
    };

    let actors: Vec<SavedActor> = scan
        .iter(world)
        .filter_map(|(entity, kind, actor, transform, dimension)| {
            let chunk = (*dimension, (transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
            only.is_none_or(|only| only.contains(&chunk)).then_some((entity, kind.0, actor.unique_id, chunk))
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
        .iter()
        .filter(|chunk| !chunks.contains_key(chunk) && only.is_none_or(|only| only.contains(chunk)))
        .copied()
        .collect();
    for chunk in emptied {
        chunks.entry(chunk).or_default();
    }

    let saved_ids: HashSet<i64> = chunks.values().flatten().map(|(id, _)| *id).collect();
    for ((dimension, x, z), entities) in &chunks {
        let Some(dimension_type) = DimensionType::from_id(dimension.0) else { continue };
        let previously_stored = world.resource::<StoredActorChunks>().0.contains(&(*dimension, *x, *z));
        if let Err(err) = storage.save_entities(dimension_type, *x, *z, entities, &saved_ids, previously_stored) {
            error!("failed to save the actors of chunk ({x}, {z}) in {}: {err}", dimension_type.name());
            continue;
        }
        let stored = &mut world.resource_mut::<StoredActorChunks>().0;
        if entities.is_empty() {
            stored.remove(&(*dimension, *x, *z));
        } else {
            stored.insert((*dimension, *x, *z));
        }
    }
    storage.schedule_flush();

    if despawn {
        for (entity, ..) in actors {
            world.entity_mut(entity).insert(Despawn);
        }
    }
}

pub fn save_unloaded_chunk_actors(world: &mut World, mut scan: Local<Option<ActorScan>>) {
    let unloaded: HashSet<ActorChunk> = world
        .query::<&mut Dimension>()
        .iter_mut(world)
        .flat_map(|mut dimension| {
            let id = dimension.id();
            dimension.take_unloaded().into_iter().map(move |(x, z)| (id, x, z))
        })
        .collect();
    if unloaded.is_empty() {
        return;
    }
    let scan = scan.get_or_insert_with(|| QueryState::new(world));
    save_actors(world, scan, Some(&unloaded), true);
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
    use crate::level::storage::LevelStorage;
    use crate::level::{DefaultLevel, InLevel, Level, levels};
    use crate::registry::block_registry::BlockRegistry;
    use crate::server::ServerState;
    use crate::worldgen::void::VoidGenerator;
    use bevy_ecs::schedule::Schedule;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_vanilla_data::VanillaBlocks;
    use glam::{Vec2, Vec3};
    use std::path::PathBuf;
    use std::sync::Arc;

    const MOB: ActorKind = ActorKind::new("test:mob", 0.9, 0.9).physics(0.08, 0.02).mob(0.25, 0.0).health(10.0);

    fn load(dimension: &mut Dimension, x: i32, z: i32) {
        dimension.request_chunk(x, z);
        while dimension.get_chunk(x, z).is_none() {
            dimension.tick();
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

    fn world_with_level(name: &str) -> (World, Arc<LevelStorage>, PathBuf) {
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
        let storage = level.storage().cloned().expect("storage opens");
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
        load(&mut levels::dimension_mut(&mut world, DimensionId(0)).expect("overworld dimension not initialised"), 1, -1);
        (world, storage, directory)
    }

    #[test]
    fn dead_actors_are_not_saved() {
        let (mut world, storage, directory) = world_with_level("dead");
        pig(&mut world, 7);
        let dying = pig(&mut world, 8);
        world.entity_mut(dying).insert(Dead);
        save_all_actors(&mut world);
        assert_eq!(storage.load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_chunk_unloaded_and_loaded_again_in_one_tick_keeps_one_copy_of_its_actors() {
        let (mut world, storage, directory) = world_with_level("reload");
        pig(&mut world, 7);
        save_all_actors(&mut world);

        let mut dimension = levels::dimension_mut(&mut world, DimensionId(0)).expect("overworld dimension not initialised");
        dimension.unload_candidates(&mut HashSet::from([(1, -1)]), |_, _| false, 8, &mut Default::default());
        load(&mut dimension, 1, -1);
        assert!(dimension.has_available() && dimension.has_unloaded());

        let mut schedule = Schedule::default();
        schedule.add_systems(chunk_actor_systems());
        schedule.run(&mut world);

        let live = world.query_filtered::<&ActorId, Without<Despawn>>().iter(&world).count();
        assert_eq!(live, 1);
        assert_eq!(storage.load_entities(DimensionType::Overworld, 1, -1).unwrap().len(), 1);
        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }
}
