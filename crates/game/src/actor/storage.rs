use crate::actor::kind::ActorRegistry;
use crate::actor::viewers::Despawn;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::chunk_actors::{ChunkActors, ListedActor};
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::Dimension;
use crate::level::{Dimensions, levels};
use crate::player::health::Dead;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::{Component, Entity, IntoScheduleConfigs, Res, Resource, World};
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::system::ScheduleSystem;
use bevy_ecs::world::DeferredWorld;
use chorus_level::storage::{ActorBatch, EntitiesResult, StorageHandle, StorageResult, StoredActors};
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::error;

pub type SaveActor = fn(&World, Entity) -> Option<nbtx::Value>;
pub type LoadActor = fn(&mut World, &nbtx::Value, DimensionId) -> Option<Entity>;

#[derive(Component, Clone, Copy, Debug)]
#[component(on_add = queue_unlisted)]
pub struct ActorIdentifier(pub &'static str);

#[derive(Resource, Default)]
pub struct UnlistedActors(Vec<Entity>);

fn queue_unlisted(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut unlisted) = world.get_resource_mut::<UnlistedActors>() {
        unlisted.0.push(context.entity);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkAddress {
    pub dimension: DimensionId,
    pub x: i32,
    pub z: i32,
}

impl ChunkAddress {
    fn of(world: &World, entity: Entity) -> Option<Self> {
        let actor = world.get_entity(entity).ok().filter(|actor| !actor.contains::<Despawn>())?;
        let position = actor.get::<Transform>()?.position;
        Some(Self {
            dimension: *actor.get::<DimensionId>()?,
            x: (position.x.floor() as i32) >> 4,
            z: (position.z.floor() as i32) >> 4,
        })
    }

    fn storage_dimension(&self) -> Option<DimensionType> {
        DimensionType::from_id(self.dimension.0)
    }
}

pub const ACTOR_LOADS_PER_TICK: usize = 24;

const FINISH_LOADS_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct WaitingSave {
    ids: Vec<i64>,
    batch: ActorBatch,
}

#[derive(Resource)]
pub struct ActorLoading {
    queue: VecDeque<ChunkAddress>,
    queued: HashSet<ChunkAddress>,
    requested: HashSet<ChunkAddress>,
    waiting_saves: HashMap<ChunkAddress, WaitingSave>,
    sink: Sender<EntitiesResult>,
    replies: Receiver<EntitiesResult>,
}

impl Default for ActorLoading {
    fn default() -> Self {
        let (sink, replies) = unbounded();
        Self {
            queue: VecDeque::new(),
            queued: HashSet::new(),
            requested: HashSet::new(),
            waiting_saves: HashMap::new(),
            sink,
            replies,
        }
    }
}

impl ActorLoading {
    pub fn is_pending(&self, dimension: DimensionId, x: i32, z: i32) -> bool {
        let chunk = ChunkAddress { dimension, x, z };
        self.queued.contains(&chunk) || self.requested.contains(&chunk)
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty() && self.requested.is_empty()
    }

    fn push(&mut self, chunk: ChunkAddress) {
        if self.queued.insert(chunk) {
            self.queue.push_back(chunk);
        }
    }

    fn pop(&mut self) -> Option<ChunkAddress> {
        let chunk = self.queue.pop_front()?;
        self.queued.remove(&chunk);
        Some(chunk)
    }

    fn request(&mut self, storage: &StorageHandle, dimension: DimensionType, chunk: ChunkAddress) {
        if self.requested.insert(chunk) {
            storage.request_entities(dimension, chunk.x, chunk.z, self.sink.clone());
        }
    }
}

pub fn has_loading_actors(level: Option<Dimensions>, loading: Option<Res<ActorLoading>>) -> bool {
    loading.is_some_and(|loading| !loading.is_empty()) || level.is_some_and(|level| level.iter().any(Dimension::has_available))
}

pub fn has_unloaded_chunks(level: Option<Dimensions>) -> bool {
    level.is_some_and(|level| level.iter().any(Dimension::has_unloaded))
}

pub fn list_actors(world: &mut World) {
    world.init_resource::<UnlistedActors>();
    let (mut gone, mut crossed) = (Vec::new(), Vec::new());
    for dimension in levels::dimensions(world) {
        let id = dimension.id();
        for ((x, z), chunk) in dimension.loaded_chunks() {
            let held = ChunkAddress { dimension: id, x, z };
            for actor in chunk.actors().iter() {
                match ChunkAddress::of(world, actor.entity) {
                    Some(target) if target != held => crossed.push((actor.entity, held, target)),
                    None if actor.stored_id.is_none() && !world.entities().contains(actor.entity) => gone.push((actor.entity, held)),
                    _ => {}
                }
            }
        }
    }
    for (entity, held) in gone {
        chunk_actors_mut(world, held, |actors| actors.remove(entity));
    }
    for (entity, held, target) in crossed {
        if chunk_actors_mut(world, target, |actors| actors.is_loaded()) == Some(true)
            && let Some(actor) = chunk_actors_mut(world, held, |actors| actors.leave(entity)).flatten()
        {
            chunk_actors_mut(world, target, |actors| actors.enter(actor));
        }
    }
    let mut unlisted = std::mem::take(&mut world.resource_mut::<UnlistedActors>().0);
    unlisted.retain(|&entity| {
        let Some(chunk) = ChunkAddress::of(world, entity) else { return false };
        chunk_actors_mut(world, chunk, |actors| actors.add(ListedActor { entity, stored_id: None })).is_none()
    });
    world.resource_mut::<UnlistedActors>().0.append(&mut unlisted);
}

fn default_storage(world: &World) -> Option<Arc<StorageHandle>> {
    levels::default_level(world).storage().cloned()
}

fn chunk_actors_mut<T>(world: &mut World, chunk: ChunkAddress, change: impl FnOnce(&mut ChunkActors) -> T) -> Option<T> {
    let mut dimension = levels::dimension_mut(world, chunk.dimension)?;
    dimension.chunk_actors_mut(chunk.x, chunk.z).map(change)
}

fn awaits_actors(world: &World, chunk: ChunkAddress) -> bool {
    levels::dimension(world, chunk.dimension)
        .and_then(|dimension| dimension.get_chunk(chunk.x, chunk.z))
        .is_some_and(|chunk| !chunk.actors().is_loaded())
}

pub fn load_chunk_actors(world: &mut World) {
    world.init_resource::<ActorLoading>();
    let storage = default_storage(world);
    let available: Vec<ChunkAddress> = world
        .query::<&mut Dimension>()
        .iter_mut(world)
        .flat_map(|mut dimension| {
            let id = dimension.id();
            dimension.take_available().into_iter().map(move |(x, z)| ChunkAddress { dimension: id, x, z })
        })
        .collect();
    for chunk in available {
        if storage.is_some() && chunk.storage_dimension().is_some() {
            world.resource_mut::<ActorLoading>().push(chunk);
        } else {
            chunk_actors_mut(world, chunk, |actors| actors.finish_loading(Vec::new()));
        }
    }
    let Some(storage) = storage else { return };
    for _ in 0..ACTOR_LOADS_PER_TICK {
        let Some(chunk) = world.resource_mut::<ActorLoading>().pop() else { break };
        request_actors(world, &storage, chunk);
    }
    spawn_stored_actors(world, &storage);
}

fn request_actors(world: &mut World, storage: &StorageHandle, chunk: ChunkAddress) {
    if let Some(dimension) = chunk.storage_dimension()
        && awaits_actors(world, chunk)
    {
        world.resource_mut::<ActorLoading>().request(storage, dimension, chunk);
    }
}

fn spawn_stored_actors(world: &mut World, storage: &StorageHandle) {
    let replies: Vec<EntitiesResult> = world.resource::<ActorLoading>().replies.try_iter().collect();
    for (dimension, x, z, loaded) in replies {
        let chunk = ChunkAddress {
            dimension: DimensionId(dimension.id()),
            x,
            z,
        };
        let mut loading = world.resource_mut::<ActorLoading>();
        loading.requested.remove(&chunk);
        let waiting = loading.waiting_saves.remove(&chunk);
        let stored = match loaded {
            Ok(stored) => stored,
            Err(err) => {
                let lost = waiting.map_or(0, |waiting| waiting.ids.len());
                error!("failed to load the actors of chunk ({x}, {z}) in {}, {lost} new ones are not saved: {err}", dimension.name());
                continue;
            }
        };
        if let Some(WaitingSave { mut ids, mut batch }) = waiting {
            ids.extend(stored.actors.iter().map(|(id, _)| *id));
            batch.put_chunk(dimension, x, z, &ids);
            storage.write_actors(batch);
            if awaits_actors(world, chunk) {
                world.resource_mut::<ActorLoading>().push(chunk);
            }
        } else if awaits_actors(world, chunk) {
            spawn_actors(world, chunk, stored);
        }
    }
}

fn spawn_actors(world: &mut World, chunk: ChunkAddress, stored: StoredActors) {
    let (mut unknown, mut spawned) = (Vec::new(), Vec::new());
    for (id, nbt) in stored.actors {
        let entity = nbt.and_then(|nbt| {
            let load = world.resource::<ActorRegistry>().get(&identifier(&nbt)?)?.load;
            load(world, &nbt, chunk.dimension)
        });
        match entity {
            Some(entity) => spawned.push(ListedActor { entity, stored_id: Some(id) }),
            None => unknown.push(id),
        }
    }
    world.resource_mut::<UnlistedActors>().0.retain(|entity| !spawned.iter().any(|actor| actor.entity == *entity));
    chunk_actors_mut(world, chunk, |actors| {
        actors.finish_loading(unknown);
        spawned.into_iter().for_each(|actor| actors.add(actor));
    });
}

fn identifier(nbt: &nbtx::Value) -> Option<String> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    match tag.get("identifier".as_bytes()) {
        Some(nbtx::Value::String(identifier)) => Some(identifier.to_string()),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gone {
    Delete,
    Keep,
}

fn write_actors(world: &World, actors: &mut ChunkActors, batch: &mut ActorBatch, gone: Gone) -> Vec<i64> {
    let mut ids = actors.unknown().to_vec();
    actors.retain_mut(|actor| {
        let previous = actor.stored_id;
        match write_actor(world, actor.entity, batch) {
            Some(Ok(id)) => actor.stored_id = Some(id),
            Some(Err(err)) => error!("failed to save actor {:?}: {err}", actor.entity),
            None if gone == Gone::Delete => actor.stored_id = None,
            None => {}
        }
        if previous != actor.stored_id
            && let Some(previous) = previous
        {
            batch.delete_actor(previous);
        }
        ids.extend(actor.stored_id);
        actor.stored_id.is_some() || world.entities().contains(actor.entity)
    });
    actors.finish_saving();
    ids
}

fn write_actor(world: &World, entity: Entity, batch: &mut ActorBatch) -> Option<StorageResult<i64>> {
    let actor = world.get_entity(entity).ok().filter(|actor| !actor.contains::<Dead>() && !actor.contains::<Despawn>())?;
    let id = actor.get::<ActorId>()?.unique_id;
    let kind = world.resource::<ActorRegistry>().get(actor.get::<ActorIdentifier>()?.0)?;
    let nbt = (kind.save)(world, entity)?;
    Some(batch.put_actor(id, &nbt).map(|()| id))
}

fn save_loaded_chunks(world: &mut World, batch: &mut ActorBatch, selected: fn(&ChunkActors) -> bool, gone: Gone) {
    let chunks: Vec<ChunkAddress> = world
        .query::<&Dimension>()
        .iter(world)
        .flat_map(|dimension| {
            let id = dimension.id();
            dimension
                .loaded_chunks()
                .filter(|(_, chunk)| selected(chunk.actors()))
                .map(move |((x, z), _)| ChunkAddress { dimension: id, x, z })
        })
        .collect();
    for chunk in chunks {
        let Some(dimension) = chunk.storage_dimension() else { continue };
        let Some(mut actors) = chunk_actors_mut(world, chunk, std::mem::take) else { continue };
        let ids = write_actors(world, &mut actors, batch, gone);
        batch.put_chunk(dimension, chunk.x, chunk.z, &ids);
        chunk_actors_mut(world, chunk, |held| *held = actors);
    }
}

pub fn save_unloaded_actors(world: &mut World) {
    world.init_resource::<ActorLoading>();
    let storage = default_storage(world);
    let mut unloaded: Vec<(ChunkAddress, ChunkActors)> = world
        .query::<&mut Dimension>()
        .iter_mut(world)
        .flat_map(|mut dimension| {
            let id = dimension.id();
            dimension.take_unloaded().into_iter().map(move |((x, z), actors)| (ChunkAddress { dimension: id, x, z }, actors))
        })
        .collect();
    if unloaded.is_empty() {
        return;
    }
    world.init_resource::<UnlistedActors>();
    let mut unlisted = std::mem::take(&mut world.resource_mut::<UnlistedActors>().0);
    let Some(storage) = storage else {
        unlisted.extend(unloaded.iter().flat_map(|(_, actors)| actors.iter()).map(|actor| actor.entity));
        world.resource_mut::<UnlistedActors>().0 = unlisted;
        return;
    };
    unlisted.retain(|&entity| {
        let Some(address) = ChunkAddress::of(world, entity) else { return false };
        let Some((_, actors)) = unloaded.iter_mut().find(|(chunk, _)| *chunk == address) else {
            return true;
        };
        actors.add(ListedActor { entity, stored_id: None });
        false
    });
    world.resource_mut::<UnlistedActors>().0 = unlisted;

    let mut batch = ActorBatch::default();
    for (chunk, actors) in &mut unloaded {
        if let Some(dimension) = chunk.storage_dimension() {
            if actors.needs_save() {
                let ids = write_actors(world, actors, &mut batch, Gone::Delete);
                batch.put_chunk(dimension, chunk.x, chunk.z, &ids);
            } else if !actors.is_loaded() && !actors.is_empty() {
                let mut waiting = world.resource_mut::<ActorLoading>().waiting_saves.remove(chunk).unwrap_or_default();
                waiting.ids.extend(write_actors(world, actors, &mut waiting.batch, Gone::Delete));
                let mut loading = world.resource_mut::<ActorLoading>();
                loading.waiting_saves.insert(*chunk, waiting);
                loading.request(&storage, dimension, *chunk);
            }
        }
        for actor in actors.iter() {
            if let Ok(mut entity) = world.get_entity_mut(actor.entity) {
                entity.insert(Despawn);
            }
        }
    }
    save_loaded_chunks(world, &mut batch, |actors| actors.is_loaded() && actors.has_crossed(), Gone::Keep);
    storage.write_actors(batch);
}

pub fn finish_actor_loads(world: &mut World) {
    let Some(storage) = default_storage(world) else { return };
    save_unloaded_actors(world);
    let started = Instant::now();
    loop {
        while let Some(chunk) = world.resource_mut::<ActorLoading>().pop() {
            let occupied = levels::dimension(world, chunk.dimension)
                .and_then(|dimension| dimension.get_chunk(chunk.x, chunk.z))
                .is_some_and(|chunk| !chunk.actors().is_empty());
            if occupied {
                request_actors(world, &storage, chunk);
            }
        }
        spawn_stored_actors(world, &storage);
        let loading = world.resource::<ActorLoading>();
        if loading.is_empty() {
            return;
        }
        if started.elapsed() > FINISH_LOADS_TIMEOUT {
            error!("gave up waiting for the actors of {} chunks before saving", loading.requested.len());
            return;
        }
        let Some(storage) = levels::default_storage_mut(world) else { return };
        storage.drive_requests(Instant::now() + Duration::from_millis(1));
        if !storage.has_work() {
            std::thread::yield_now();
        }
    }
}

pub fn save_all_actors(world: &mut World) {
    let Some(storage) = default_storage(world) else { return };
    save_unloaded_actors(world);
    list_actors(world);
    let mut batch = ActorBatch::default();
    save_loaded_chunks(world, &mut batch, ChunkActors::needs_save, Gone::Delete);
    storage.write_actors(batch);
}

pub fn chunk_actor_systems() -> ScheduleConfigs<ScheduleSystem> {
    (list_actors, save_unloaded_actors.run_if(has_unloaded_chunks), load_chunk_actors.run_if(has_loading_actors)).chain()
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
    use bevy_ecs::prelude::{With, Without};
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

    fn world_with_level(name: &str) -> (World, PathBuf) {
        bevy_tasks::ComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::IoTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let directory = std::env::temp_dir().join(format!("chorus_actor_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut world = World::new();
        world.init_resource::<UnlistedActors>();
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

    fn mob_at(world: &mut World, id: i64, x: f32) -> Entity {
        MOB.spawn_in_world(
            world,
            SpawnContext {
                actor: ActorId { unique_id: id, runtime_id: id as u64 },
                position: Vec3::new(x, 64.0, -3.25),
                rotation: Vec2::ZERO,
                velocity: Vec3::ZERO,
                dimension: DimensionId(0),
            },
        )
    }

    fn run_systems(world: &mut World) {
        let mut schedule = Schedule::default();
        schedule.add_systems(chunk_actor_systems());
        schedule.run(world);
    }

    fn despawn_marked(world: &mut World) {
        let marked: Vec<Entity> = world.query_filtered::<Entity, With<Despawn>>().iter(world).collect();
        for entity in marked {
            world.despawn(entity);
        }
    }

    fn finish_loading(world: &mut World) {
        let started = Instant::now();
        run_systems(world);
        while !world.resource::<ActorLoading>().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "the actor load never answered");
            levels::default_storage_mut(world).unwrap().drive_requests(Instant::now() + Duration::from_millis(1));
            run_systems(world);
        }
    }

    fn load_with_actors(world: &mut World, x: i32) {
        load(world, x, -1);
        finish_loading(world);
    }

    fn leave_view(world: &mut World, x: i32) {
        overworld(world).unload_candidates(&mut HashSet::from([(x, -1)]), |_, _| false, 8, &mut Default::default());
        assert!(levels::dimension(world, DimensionId(0)).unwrap().get_chunk(x, -1).is_none());
    }

    fn unload(world: &mut World, x: i32) {
        leave_view(world, x);
        run_systems(world);
        despawn_marked(world);
    }

    fn stored(world: &mut World, x: i32) -> Vec<i64> {
        let mut ids: Vec<i64> = levels::default_storage_mut(world)
            .unwrap()
            .load_entities(DimensionType::Overworld, x, -1)
            .unwrap()
            .iter()
            .map(|nbt| match nbt.as_compound().and_then(|tag| tag.get("UniqueID".as_bytes())) {
                Some(nbtx::Value::Long(id)) => *id,
                _ => panic!("an actor without an id"),
            })
            .collect();
        ids.sort_unstable();
        ids
    }

    fn live(world: &mut World) -> usize {
        world.query_filtered::<&ActorId, Without<Despawn>>().iter(world).count()
    }

    fn walk(world: &mut World, mob: Entity, x: f32) {
        world.get_mut::<Transform>(mob).unwrap().position.x = x;
        run_systems(world);
    }

    const FIRST: f32 = 20.5;
    const SECOND: f32 = 36.5;

    fn finish(world: World, directory: PathBuf) {
        drop(world);
        let _ = std::fs::remove_dir_all(directory);
    }

    fn crossed(name: &str) -> (World, PathBuf) {
        let (mut world, directory) = world_with_level(name);
        load_with_actors(&mut world, 2);
        let mob = mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![7], vec![]));
        walk(&mut world, mob, SECOND);
        (world, directory)
    }

    #[test]
    fn a_mob_that_crossed_a_border_survives_only_its_new_chunk_unloading() {
        let (mut world, directory) = crossed("cross_new");
        unload(&mut world, 2);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![], vec![7]));
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![], vec![7]));
        finish(world, directory);
    }

    #[test]
    fn a_mob_that_crossed_a_border_survives_both_chunks_unloading_in_either_order() {
        for (name, order) in [("cross_new_old", [2, 1]), ("cross_old_new", [1, 2])] {
            let (mut world, directory) = crossed(name);
            for x in order {
                unload(&mut world, x);
                assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![], vec![7]));
            }
            finish(world, directory);
        }
    }

    #[test]
    fn a_mob_in_an_unloaded_area_stays_with_the_chunk_it_came_from() {
        let (mut world, directory) = world_with_level("edge");
        finish_loading(&mut world);
        let mob = mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);
        walk(&mut world, mob, SECOND);
        unload(&mut world, 1);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2), live(&mut world)), (vec![7], vec![], 0));
        finish(world, directory);
    }

    #[test]
    fn a_mob_entering_a_chunk_that_is_still_loading_does_not_replace_the_mobs_stored_there() {
        let (mut world, directory) = world_with_level("entering");
        load_with_actors(&mut world, 2);
        mob_at(&mut world, 8, SECOND);
        save_all_actors(&mut world);
        unload(&mut world, 2);
        let mob = mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);

        load(&mut world, 2, -1);
        world.get_mut::<Transform>(mob).unwrap().position.x = SECOND;
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![7], vec![8]));

        finish_loading(&mut world);
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2), live(&mut world)), (vec![], vec![7, 8], 2));
        finish(world, directory);
    }

    #[test]
    fn a_mob_spawned_in_a_chunk_that_unloads_while_loading_joins_the_stored_ones() {
        let (mut world, directory) = world_with_level("merge");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);
        unload(&mut world, 1);
        load(&mut world, 1, -1);
        mob_at(&mut world, 8, FIRST);
        run_systems(&mut world);
        unload(&mut world, 1);
        assert_eq!(live(&mut world), 0);
        finish_actor_loads(&mut world);
        assert_eq!((stored(&mut world, 1), live(&mut world)), (vec![7, 8], 0));
        finish(world, directory);
    }

    #[test]
    fn actors_whose_load_lands_after_their_chunk_unloaded_stay_stored() {
        let (mut world, directory) = world_with_level("late");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        unload(&mut world, 1);
        load(&mut world, 1, -1);
        run_systems(&mut world);
        assert!(world.resource::<ActorLoading>().is_pending(DimensionId(0), 1, -1));
        unload(&mut world, 1);
        finish_loading(&mut world);
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), live(&mut world)), (vec![7], 0));
        finish(world, directory);
    }

    #[test]
    fn mobs_are_loaded_once_when_their_chunk_is_queued_twice() {
        let (mut world, directory) = world_with_level("twice");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);
        unload(&mut world, 1);
        load(&mut world, 1, -1);
        run_systems(&mut world);
        let chunk = ChunkAddress {
            dimension: DimensionId(0),
            x: 1,
            z: -1,
        };
        world.resource_mut::<ActorLoading>().push(chunk);
        finish_loading(&mut world);
        world.resource_mut::<ActorLoading>().push(chunk);
        finish_loading(&mut world);
        assert_eq!(live(&mut world), 1);
        finish(world, directory);
    }

    #[test]
    fn a_removed_mob_is_deleted_with_the_next_save_and_not_by_another_chunk_unloading() {
        let (mut world, directory) = world_with_level("removed");
        load_with_actors(&mut world, 2);
        load_with_actors(&mut world, 3);
        let taken = mob_at(&mut world, 7, FIRST);
        let walker = mob_at(&mut world, 8, FIRST);
        save_all_actors(&mut world);

        world.despawn(taken);
        walk(&mut world, walker, SECOND);
        unload(&mut world, 3);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![7], vec![8]), "the unload only moves the walker");
        save_all_actors(&mut world);
        assert_eq!((stored(&mut world, 1), stored(&mut world, 2)), (vec![], vec![8]));
        finish(world, directory);
    }

    #[test]
    fn dead_actors_are_not_saved() {
        let (mut world, directory) = world_with_level("dead");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        let dying = mob_at(&mut world, 8, FIRST);
        save_all_actors(&mut world);
        assert_eq!(stored(&mut world, 1), [7, 8]);
        world.entity_mut(dying).insert(Dead);
        save_all_actors(&mut world);
        assert_eq!(stored(&mut world, 1), [7]);
        finish(world, directory);
    }

    #[test]
    fn a_mob_removed_between_its_chunk_unloading_and_the_save_is_deleted() {
        let (mut world, directory) = world_with_level("late_removal");
        finish_loading(&mut world);
        let gone = mob_at(&mut world, 7, FIRST);
        let marked = mob_at(&mut world, 8, FIRST);
        mob_at(&mut world, 9, FIRST);
        save_all_actors(&mut world);
        leave_view(&mut world, 1);
        world.despawn(gone);
        world.entity_mut(marked).insert(Despawn);
        run_systems(&mut world);
        assert_eq!(stored(&mut world, 1), [9]);
        finish(world, directory);
    }

    #[test]
    fn a_reloaded_mob_that_is_killed_does_not_come_back() {
        let (mut world, directory) = world_with_level("killed");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        unload(&mut world, 1);
        assert_eq!(stored(&mut world, 1), [7]);
        load_with_actors(&mut world, 1);
        assert_eq!(live(&mut world), 1);
        let mob = world.query_filtered::<Entity, With<ActorId>>().iter(&world).next().unwrap();
        world.despawn(mob);
        save_all_actors(&mut world);
        assert!(stored(&mut world, 1).is_empty());
        finish(world, directory);
    }

    #[test]
    fn mobs_of_an_unknown_kind_stay_stored() {
        let (mut world, directory) = world_with_level("unknown");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        unload(&mut world, 1);
        let kinds = std::mem::take(&mut *world.resource_mut::<ActorRegistry>());
        load_with_actors(&mut world, 1);
        assert_eq!(live(&mut world), 0);
        *world.resource_mut::<ActorRegistry>() = kinds;
        mob_at(&mut world, 8, FIRST);
        save_all_actors(&mut world);
        assert_eq!(stored(&mut world, 1), [7, 8]);
        finish(world, directory);
    }

    #[test]
    fn a_chunk_unloaded_and_loaded_again_in_one_tick_keeps_one_copy_of_its_actors() {
        let (mut world, directory) = world_with_level("reload");
        finish_loading(&mut world);
        mob_at(&mut world, 7, FIRST);
        save_all_actors(&mut world);
        leave_view(&mut world, 1);
        load(&mut world, 1, -1);
        let dimension = overworld(&mut world);
        assert!(dimension.has_available() && dimension.has_unloaded());
        finish_loading(&mut world);
        assert_eq!((live(&mut world), stored(&mut world, 1)), (1, vec![7]));
        finish(world, directory);
    }
}
