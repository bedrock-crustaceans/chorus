use crate::actor::kind::ActorRegistry;
use crate::actor::viewers::Despawn;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::Level;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::Dimension;
use bevy_ecs::prelude::{Component, Entity, Local, QueryState, Res, Resource, Without, World};
use std::collections::{HashMap, HashSet, VecDeque};
use tracing::error;

pub type SaveActor = fn(&World, Entity) -> Option<nbtx::Value>;
pub type LoadActor = fn(&mut World, &nbtx::Value, i32) -> Option<Entity>;

#[derive(Component, Clone, Copy, Debug)]
pub struct ActorIdentifier(pub &'static str);

#[derive(Resource, Default)]
struct StoredActorChunks(HashSet<(i32, i32, i32)>);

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

type ActorChunk = (i32, i32, i32);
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

    pub fn is_pending(&self, dimension: i32, x: i32, z: i32) -> bool {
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

pub fn has_available_chunks(level: Option<Res<Level>>, queue: Option<Res<ActorLoadQueue>>) -> bool {
    queue.is_some_and(|queue| !queue.is_empty()) || level.is_some_and(|level| level.dimensions().any(Dimension::has_available))
}

pub fn has_unloaded_chunks(level: Option<Res<Level>>) -> bool {
    level.is_some_and(|level| level.dimensions().any(Dimension::has_unloaded))
}

pub fn load_chunk_actors(world: &mut World) {
    world.init_resource::<StoredActorChunks>();
    world.init_resource::<ActorLoadQueue>();
    let Some(mut level) = world.get_resource_mut::<Level>() else { return };
    let Some(storage) = level.storage().cloned() else { return };
    let available: Vec<ActorChunk> = level
        .dimensions_mut()
        .flat_map(|dimension| {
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
        let Some(dimension) = DimensionType::from_id(dimension_id) else { continue };
        let still_loaded = world.resource::<Level>().dimension(dimension_id).is_some_and(|dimension| dimension.get_chunk(x, z).is_some());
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
    let Some(storage) = world.get_resource::<Level>().and_then(|level| level.storage().cloned()) else {
        return;
    };

    let actors: Vec<SavedActor> = scan
        .iter(world)
        .filter_map(|(entity, kind, actor, transform, dimension)| {
            let chunk = (dimension.0, (transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
            only.is_none_or(|only| only.contains(&chunk)).then_some((entity, kind.0, actor.unique_id, chunk))
        })
        .collect();

    let mut chunks: HashMap<ActorChunk, Vec<(i64, nbtx::Value)>> = HashMap::new();
    for &(entity, kind, unique_id, chunk) in &actors {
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
        let Some(dimension_type) = DimensionType::from_id(*dimension) else { continue };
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
    let Some(mut level) = world.get_resource_mut::<Level>() else { return };
    let unloaded: HashSet<ActorChunk> = level
        .dimensions_mut()
        .flat_map(|dimension| {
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

pub fn save_all_actors(world: &mut World) {
    let mut scan = ActorScan::new(world);
    save_actors(world, &mut scan, None, false);
}
