use bevy_ecs::prelude::World;
use bevy_ecs::related;
use chorus_level::dimension_type::DimensionType;
use chorus_level::generator::stock::void::VoidGenerator;
use chorus_level::level::Level;
use chorus_level::{DefaultLevel, Dimension, DimensionId, DimensionIndex, InLevel, LevelDimensions, levels};

fn void() -> VoidGenerator {
    VoidGenerator {
        biome: 1,
        air_id: 0,
        min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
        sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
    }
}

fn world(id: DimensionId) -> Dimension {
    Dimension::new(DimensionType::Overworld, void()).with_world_id(id)
}

fn ecs() -> World {
    let mut ecs = World::new();
    ecs.init_resource::<DimensionIndex>();
    let level = ecs.spawn(Level::in_memory("test", 0)).id();
    ecs.insert_resource(DefaultLevel(level));
    ecs
}

#[test]
fn a_world_has_an_id_of_its_own_but_looks_like_its_dimension_type() {
    let mut ecs = ecs();
    let level = ecs.resource::<DefaultLevel>().0;
    ecs.spawn((world(DimensionId(1000)), InLevel(level)));
    let world = levels::dimension(&ecs, DimensionId(1000)).expect("the world exists");
    assert_eq!(world.id(), DimensionId(1000));
    assert_eq!(world.network_id(), DimensionType::Overworld.id());
    assert!(!world.is_persistent());
}

#[test]
fn levels_hold_their_own_dimensions_side_by_side() {
    let mut ecs = ecs();
    let main = ecs.resource::<DefaultLevel>().0;
    ecs.spawn((Dimension::new(DimensionType::Overworld, void()), InLevel(main)));
    let first = ecs.spawn((Level::in_memory("first", 0), related!(LevelDimensions[world(DimensionId(1000))]))).id();
    ecs.spawn((Level::in_memory("second", 0), related!(LevelDimensions[world(DimensionId(1001))])));
    assert!([0, 1000, 1001].into_iter().all(|id| levels::dimension(&ecs, DimensionId(id)).is_some()));
    assert_eq!(ecs.get::<LevelDimensions>(first).map(|dimensions| dimensions.entities().len()), Some(1));
    ecs.despawn(first);
    assert!(levels::dimension(&ecs, DimensionId(1000)).is_none());
    assert!(levels::dimension(&ecs, DimensionId(0)).is_some() && levels::dimension(&ecs, DimensionId(1001)).is_some());
}

#[test]
fn spawning_a_dimension_again_replaces_it() {
    let mut ecs = ecs();
    let level = ecs.resource::<DefaultLevel>().0;
    ecs.spawn((world(DimensionId(1000)), InLevel(level)));
    let second = ecs.spawn((world(DimensionId(1000)), InLevel(level))).id();
    assert_eq!(ecs.query::<&Dimension>().iter(&ecs).filter(|dimension| dimension.id() == DimensionId(1000)).count(), 1);
    assert_eq!(ecs.resource::<DimensionIndex>().get(DimensionId(1000)), Some(second));
}

#[test]
fn a_dimension_takes_the_settings_of_the_level_it_joins() {
    let mut ecs = ecs();
    let main = ecs.resource::<DefaultLevel>().0;
    let instance = ecs.get::<Level>(main).unwrap().derive("instance", None).0;
    ecs.spawn((instance, related!(LevelDimensions[world(DimensionId(1000))])));
    let mut world = levels::dimension_mut(&mut ecs, DimensionId(1000)).unwrap();
    assert_eq!(world.unload_chunks(|_, _| false, &mut Default::default()), 0);
}
