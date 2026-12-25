use super::*;
use crate::chunk::Chunk;
use crate::dimension_type::DimensionType;
use crate::generator::dimension::Dimension;
use crate::generator::stock::void::VoidGenerator;
use crate::storage::LevelStorage;
use crate::test_util::Lcg;
use bevy_app::App;
use bevy_ecs::prelude::{Component, Entity, World};
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_core::math::BlockPos;
use glam::IVec3;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Component, Clone, Debug, PartialEq)]
struct Marker(i32);

impl Marker {
    fn load(_: &BlockEntityComponent, stored: &Stored) -> Option<Self> {
        Some(match stored.get("marker") {
            Some(nbtx::Value::Int(value)) => Self(*value),
            _ => Self(0),
        })
    }

    fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert("marker".into(), nbtx::Value::Int(self.0));
    }
}

struct TempWorld(PathBuf);

impl TempWorld {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("chorus-block-entity-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for TempWorld {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    registry
}

fn block(world: &World, name: &str) -> BlockId {
    world.resource::<BlockRegistry>().get_block_id(name).expect(name)
}

fn dimension(registry: &BlockRegistry) -> Dimension {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    Dimension::new(
        DimensionType::Overworld,
        VoidGenerator {
            biome: 1,
            air_id: registry.air().raw(),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        },
    )
}

fn empty_chunk(registry: &BlockRegistry, x: i32, z: i32) -> Chunk {
    Chunk::new(x, z, DimensionType::Overworld.min_sub_chunk_y(), DimensionType::Overworld.sub_chunk_count(), registry.air().raw(), 1)
}

fn app_with(dimension: impl FnOnce(&BlockRegistry) -> Dimension) -> (App, Entity) {
    let mut app = App::new();
    let registry = registry();
    let dimension = dimension(&registry);
    app.insert_resource(registry)
        .add_plugins(BlockEntityPlugin::<BlockEntityComponent, Marker>::new(Marker::load, Marker::save));
    let entity = app.world_mut().spawn(dimension).id();
    track_block_entity_chunks(app.world_mut());
    (app, entity)
}

fn app() -> (App, Entity) {
    app_with(|registry| {
        let mut dimension = dimension(registry);
        dimension.insert_chunk(0, 0, Arc::new(empty_chunk(registry, 0, 0)));
        dimension
    })
}

fn set(app: &mut App, dimension: Entity, pos: IVec3, name: &str) {
    let block = block(app.world(), name);
    app.world_mut().get_mut::<Dimension>(dimension).unwrap().set_block(BlockPos::from(pos), 0, block);
    reconcile_block_entities(app.world_mut());
}

fn at(app: &App, dimension: Entity, pos: IVec3) -> Option<Entity> {
    app.world().get::<BlockEntityIndex>(dimension).unwrap().get(pos)
}

fn bytes(tag: &nbtx::Compound) -> Vec<u8> {
    nbtx::to_le_bytes(&nbtx::Value::Compound(tag.clone())).unwrap()
}

#[test]
fn placing_a_block_entity_block_spawns_its_entity_and_breaking_it_despawns_it() {
    let (mut app, dimension) = app();
    let pos = IVec3::new(3, 10, 4);
    set(&mut app, dimension, pos, "minecraft:chest");
    let entity = at(&app, dimension, pos).expect("the chest has an entity");
    assert_eq!(app.world().get::<Marker>(entity), Some(&Marker(0)));
    assert_eq!(app.world().get::<BlockEntityOf>(entity), Some(&BlockEntityOf(dimension)));

    set(&mut app, dimension, pos, "minecraft:stone");
    assert_eq!(at(&app, dimension, pos), None);
    assert!(app.world().get_entity(entity).is_err());
}

#[test]
fn a_swap_to_a_block_with_the_same_block_entity_keeps_the_entity() {
    let (mut app, dimension) = app();
    let pos = IVec3::new(3, 10, 4);
    set(&mut app, dimension, pos, "minecraft:furnace");
    let furnace = at(&app, dimension, pos).unwrap();
    app.world_mut().get_mut::<Marker>(furnace).unwrap().0 = 7;

    set(&mut app, dimension, pos, "minecraft:lit_furnace");
    assert_eq!(at(&app, dimension, pos), Some(furnace));
    assert_eq!(app.world().get::<Marker>(furnace), Some(&Marker(7)));

    set(&mut app, dimension, pos, "minecraft:chest");
    let chest = at(&app, dimension, pos).unwrap();
    assert_ne!(chest, furnace);
    assert_eq!(app.world().get::<Marker>(chest), Some(&Marker(0)));
}

#[test]
fn a_moved_entity_is_found_at_its_new_position_only() {
    let (mut app, dimension) = app();
    let (from, to) = (IVec3::new(1, 10, 1), IVec3::new(2, 10, 1));
    set(&mut app, dimension, from, "minecraft:chest");
    let entity = at(&app, dimension, from).unwrap();
    app.world_mut().entity_mut(entity).insert(BlockEntity { pos: to });
    assert_eq!(at(&app, dimension, from), None);
    assert_eq!(at(&app, dimension, to), Some(entity));
}

#[test]
fn a_loaded_chunk_hands_its_nbt_to_the_entities_and_stores_it_back_unchanged() {
    let pos = IVec3::new(5, 12, 6);
    let mut original = nbtx::Compound::new();
    original.insert("Findable".into(), nbtx::Value::Byte(0));
    original.insert("id".into(), nbtx::Value::String("Chest".into()));
    original.insert("isMovable".into(), nbtx::Value::Byte(1));
    original.insert("marker".into(), nbtx::Value::Int(5));
    original.insert("CustomName".into(), nbtx::Value::String("Loot".into()));
    original.insert("x".into(), nbtx::Value::Int(pos.x));
    original.insert("y".into(), nbtx::Value::Int(pos.y));
    original.insert("z".into(), nbtx::Value::Int(pos.z));
    let stored_original = original.clone();
    let (mut app, dimension) = app_with(|registry| {
        let mut chunk = empty_chunk(registry, 0, 0);
        chunk.set_block(5, 12, 6, 0, registry.get_block_id("minecraft:chest").unwrap().raw());
        chunk.set_block_entity(pos.x, pos.y, pos.z, nbtx::Value::Compound(stored_original));
        let mut dimension = dimension(registry);
        dimension.insert_chunk(0, 0, Arc::new(chunk));
        dimension
    });
    let entity = at(&app, dimension, pos).expect("the stored chest has an entity");
    assert_eq!(app.world().get::<Marker>(entity), Some(&Marker(5)));
    assert_eq!(app.world().get::<KeptNbt>(entity).unwrap().get("CustomName"), Some(&nbtx::Value::String("Loot".into())));
    assert!(app.world().get::<Dimension>(dimension).unwrap().get_chunk(0, 0).unwrap().block_entities().is_empty());

    let stored = stored_nbt(app.world_mut(), entity).unwrap();
    assert_eq!(bytes(&stored), bytes(&original));

    app.world_mut().get_mut::<Marker>(entity).unwrap().0 = 9;
    let stored = stored_nbt(app.world_mut(), entity).unwrap();
    assert_eq!(stored.keys().collect::<Vec<_>>(), original.keys().collect::<Vec<_>>());
    assert_eq!(stored.get("marker".as_bytes()), Some(&nbtx::Value::Int(9)));
}

#[test]
fn a_block_without_stored_nbt_still_gets_an_entity_when_its_chunk_loads() {
    let pos = IVec3::new(9, -30, 2);
    let (app, dimension) = app_with(|registry| {
        let mut chunk = empty_chunk(registry, 0, 0);
        chunk.set_block(9, -30, 2, 0, registry.get_block_id("minecraft:barrel").unwrap().raw());
        let mut dimension = dimension(registry);
        dimension.insert_chunk(0, 0, Arc::new(chunk));
        dimension
    });
    let entity = at(&app, dimension, pos).expect("the barrel has an entity");
    assert_eq!(app.world().get::<Marker>(entity), Some(&Marker(0)));
}

#[test]
fn the_client_form_leaves_out_unsynced_components() {
    let (mut app, dimension) = app();
    let pos = IVec3::new(3, 10, 4);
    set(&mut app, dimension, pos, "minecraft:chest");
    let entity = at(&app, dimension, pos).unwrap();
    let client = app.world().get::<ClientNbt>(entity).unwrap().bytes().to_vec();
    let nbtx::Value::Compound(tag) = nbtx::from_varint_bytes::<nbtx::Value>(&mut client.as_slice()).unwrap() else {
        panic!("the client form is a compound");
    };
    assert_eq!(tag.get("id".as_bytes()), Some(&nbtx::Value::String("Chest".into())));
    assert!(tag.get("marker".as_bytes()).is_none());
}

#[test]
fn an_unloaded_chunk_keeps_its_entities_as_nbt_and_brings_them_back() {
    let pos = IVec3::new(3, 10, 4);
    let (mut app, dimension) = app_with(|registry| {
        let mut chunk = empty_chunk(registry, 0, 0);
        chunk.set_block(3, 10, 4, 0, registry.get_block_id("minecraft:chest").unwrap().raw());
        chunk.mark_saved();
        let mut dimension = dimension(registry);
        dimension.set_chunk_cache(1.0);
        dimension.set_focus(&[(0, 0)], 4, 50);
        dimension.insert_chunk(0, 0, Arc::new(chunk));
        dimension
    });
    let entity = at(&app, dimension, pos).unwrap();
    app.world_mut().get_mut::<Marker>(entity).unwrap().0 = 4;

    let mut stored = stored_block_entities(app.world_mut(), dimension, |_| true);
    assert_eq!(app.world_mut().get_mut::<Dimension>(dimension).unwrap().unload_chunks(|_, _| false, &mut stored), 1);
    track_block_entity_chunks(app.world_mut());
    assert!(app.world().get_entity(entity).is_err());
    assert!(app.world().get::<BlockEntityIndex>(dimension).unwrap().is_empty());

    let mut entry = app.world_mut().get_mut::<Dimension>(dimension).unwrap();
    entry.request_chunk(0, 0);
    while entry.get_chunk(0, 0).is_none() {
        entry.tick();
    }
    track_block_entity_chunks(app.world_mut());
    let back = at(&app, dimension, pos).expect("the chest came back");
    assert_eq!(app.world().get::<Marker>(back), Some(&Marker(4)));
}

#[test]
fn a_despawned_dimension_saves_its_live_block_entities() {
    let world = TempWorld::new("despawn");
    let mut storage = LevelStorage::open(&world.0, &registry(), 4).unwrap();
    let pos = IVec3::new(3, 10, 4);
    let (mut app, dimension) = app_with(|registry| {
        let mut dimension = dimension(registry).with_storage(storage.handle().clone());
        dimension.insert_chunk(0, 0, Arc::new(empty_chunk(registry, 0, 0)));
        dimension
    });
    set(&mut app, dimension, pos, "minecraft:chest");
    let entity = at(&app, dimension, pos).unwrap();
    app.world_mut().get_mut::<Marker>(entity).unwrap().0 = 3;

    app.world_mut().despawn(dimension);
    assert!(app.world().get_entity(entity).is_err());
    storage.flush_blocking().unwrap();
    let chunk = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
    let saved = chunk.block_entity_at(pos.x, pos.y, pos.z).and_then(nbtx::Value::as_compound).expect("the chest was saved");
    assert_eq!(saved.get("marker".as_bytes()), Some(&nbtx::Value::Int(3)));
    assert_eq!(saved.get("id".as_bytes()), Some(&nbtx::Value::String("Chest".into())));
}

#[test]
fn the_index_matches_the_entities_after_random_edits_moves_and_reloads() {
    let (mut app, dimension) = app();
    let names = ["minecraft:chest", "minecraft:furnace", "minecraft:lit_furnace", "minecraft:barrel", "minecraft:stone", "minecraft:air"];
    let mut random = Lcg::new(11);
    for step in 0..400 {
        let pos = IVec3::new(random.below(16) as i32, random.below(4) as i32, random.below(16) as i32);
        match random.below(10) {
            0 => {
                if let Some(entity) = at(&app, dimension, pos) {
                    let to = IVec3::new(random.below(16) as i32, 20 + random.below(4) as i32, random.below(16) as i32);
                    app.world_mut().entity_mut(entity).insert(BlockEntity { pos: to });
                }
            }
            1 if step % 50 == 1 => {
                let chunk = Arc::new(empty_chunk(app.world().resource::<BlockRegistry>(), 0, 0));
                app.world_mut().get_mut::<Dimension>(dimension).unwrap().insert_chunk(0, 0, chunk);
                track_block_entity_chunks(app.world_mut());
            }
            _ => set(&mut app, dimension, pos, names[random.below(names.len() as u32) as usize]),
        }
        app.world_mut().flush();
        let world = app.world_mut();
        let queried: BTreeMap<(i32, i32, i32), Entity> = world
            .query::<(Entity, &BlockEntity, &BlockEntityOf)>()
            .iter(world)
            .filter(|(_, _, of)| of.0 == dimension)
            .map(|(entity, at, _)| ((at.pos.x, at.pos.y, at.pos.z), entity))
            .collect();
        let index = world.get::<BlockEntityIndex>(dimension).unwrap();
        let indexed: BTreeMap<(i32, i32, i32), Entity> = index.chunks().flat_map(|chunk| index.in_chunk(chunk)).map(|(pos, entity)| ((pos.x, pos.y, pos.z), entity)).collect();
        assert_eq!(indexed, queried);
        assert_eq!(index.len(), queried.len());
    }
}

mod ticks {
    use super::*;
    use crate::block_tick::{BlockTicks, TickCtx, TickLimits};
    use bevy_ecs::prelude::{Mut, Resource};
    use std::num::NonZeroUsize;

    #[derive(Component, Clone, Debug, Default, PartialEq)]
    struct Counter(i32);

    impl Counter {
        fn load(_: &BlockEntityComponent, _: &Stored) -> Option<Self> {
            Some(Self(0))
        }

        fn save(&self, tag: &mut nbtx::Compound) {
            tag.insert("count".into(), nbtx::Value::Int(self.0));
        }
    }

    #[derive(Resource, Default)]
    struct Seen(Vec<(IVec3, i32)>);

    fn record(tick: &mut TickCtx, counter: &Counter) {
        let (pos, count) = (tick.pos(), counter.0);
        tick.commands().queue(move |world: &mut World| world.resource_mut::<Seen>().0.push((pos, count)));
    }

    fn count_and_feed_east(tick: &mut TickCtx, entity: Entity, counter: &Counter) {
        record(tick, counter);
        tick.get_mut::<Counter>(entity).unwrap().0 += 1;
        if let Some(east) = tick.block_entity(tick.pos() + IVec3::X) {
            tick.get_mut::<Counter>(east).unwrap().0 += 10;
        }
    }

    fn count_then_idle(tick: &mut TickCtx, entity: Entity, counter: &Counter) {
        record(tick, counter);
        tick.get_mut::<Counter>(entity).unwrap().0 += 1;
        tick.idle(entity);
    }

    fn break_east_then_look(tick: &mut TickCtx, _: Entity, counter: &Counter) {
        let east = tick.pos() + IVec3::X;
        let air = tick.air();
        tick.set(east, 0, air);
        let seen = if tick.block_entity(east).is_some() { 1 } else { 0 };
        record(tick, &Counter(counter.0 + seen));
    }

    fn ticking_app<M: 'static>(behavior: impl crate::block_entity::BlockEntityTickFunction<Counter, M> + Clone) -> (App, Entity) {
        let mut app = App::new();
        let registry = registry();
        let mut dimension = dimension(&registry);
        for x in -1..=1 {
            for z in -1..=1 {
                dimension.insert_chunk(x, z, Arc::new(empty_chunk(&registry, x, z)));
            }
        }
        app.insert_resource(registry).init_resource::<Seen>().add_plugins((
            BlockEntityPlugin::<BlockEntityComponent, Counter>::new(Counter::load, Counter::save),
            BlockEntityTickPlugin::<Counter>::new(behavior),
        ));
        let entity = app.world_mut().spawn(dimension).id();
        track_block_entity_chunks(app.world_mut());
        (app, entity)
    }

    fn run(app: &mut App, dimension: Entity) -> Vec<(IVec3, i32)> {
        app.world_mut().resource_scope(|world, mut ticks: Mut<BlockTicks>| {
            ticks.run(world, dimension, TickLimits::scheduled(NonZeroUsize::new(1).unwrap()), &mut 7);
        });
        reconcile_block_entities(app.world_mut());
        std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
    }

    #[test]
    fn block_entities_tick_in_position_order_and_see_writes_of_earlier_ones() {
        let (mut app, dimension) = ticking_app(count_and_feed_east);
        let (west, east) = (IVec3::new(4, 10, 4), IVec3::new(5, 10, 4));
        set(&mut app, dimension, east, "minecraft:chest");
        set(&mut app, dimension, west, "minecraft:chest");
        assert_eq!(run(&mut app, dimension), vec![(west, 0), (east, 10)]);
        let east_entity = at(&app, dimension, east).unwrap();
        assert_eq!(app.world().get::<Counter>(east_entity), Some(&Counter(11)));
    }

    #[test]
    fn an_idle_block_entity_is_skipped_until_something_writes_to_it() {
        let (mut app, dimension) = ticking_app(count_then_idle);
        let pos = IVec3::new(4, 10, 4);
        set(&mut app, dimension, pos, "minecraft:chest");
        assert_eq!(run(&mut app, dimension), vec![(pos, 0)]);
        assert!(run(&mut app, dimension).is_empty());

        let entity = at(&app, dimension, pos).unwrap();
        app.world_mut().get_mut::<Counter>(entity).unwrap().0 = 5;
        app.world_mut().run_schedule(chorus_core::schedule::Finish);
        assert_eq!(run(&mut app, dimension), vec![(pos, 5)]);
    }

    #[test]
    fn a_cell_rewritten_in_the_same_tick_has_no_block_entity() {
        let (mut app, dimension) = ticking_app(break_east_then_look);
        let (west, east) = (IVec3::new(4, 10, 4), IVec3::new(5, 10, 4));
        set(&mut app, dimension, west, "minecraft:chest");
        set(&mut app, dimension, east, "minecraft:chest");
        assert_eq!(run(&mut app, dimension), vec![(west, 0)]);
        assert_eq!(at(&app, dimension, east), None);
    }
}

#[test]
fn a_chunk_inserted_twice_before_tracking_keeps_its_stored_nbt() {
    let pos = IVec3::new(2, 12, 3);
    let (app, dimension) = app_with(|registry| {
        let mut chunk = empty_chunk(registry, 0, 0);
        chunk.set_block(2, 12, 3, 0, registry.get_block_id("minecraft:chest").unwrap().raw());
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String("Chest".into()));
        tag.insert("marker".into(), nbtx::Value::Int(4));
        for (key, value) in [("x", pos.x), ("y", pos.y), ("z", pos.z)] {
            tag.insert(key.into(), nbtx::Value::Int(value));
        }
        chunk.set_block_entity(pos.x, pos.y, pos.z, nbtx::Value::Compound(tag));
        let chunk = Arc::new(chunk);
        let mut dimension = dimension(registry);
        dimension.insert_chunk(0, 0, chunk.clone());
        dimension.insert_chunk(0, 0, chunk);
        dimension
    });
    let entity = at(&app, dimension, pos).expect("the chest has an entity");
    assert_eq!(app.world().get::<Marker>(entity), Some(&Marker(4)));
}
