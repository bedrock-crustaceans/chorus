use crate::level::dimension_type::DimensionType;
use crate::level::{DefaultLevel, Dimension, InLevel, Level};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Entity, World};
use chorus_worldgen::flat::{FlatGenerator, FlatLayer};

pub(crate) fn flat_dimension(blocks: &BlockRegistry) -> Dimension {
    flat_dimension_on(blocks, "minecraft:stone")
}

pub(crate) fn flat_dimension_on(blocks: &BlockRegistry, top: &str) -> Dimension {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    let mut dimension = Dimension::new(
        DimensionType::Overworld,
        FlatGenerator {
            layers: vec![
                FlatLayer {
                    block_id: id("minecraft:stone").raw(),
                    height: 3,
                },
                FlatLayer { block_id: id(top).raw(), height: 1 },
            ],
            biome: 1,
            air_id: id("minecraft:air").raw(),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        },
    );
    dimension.request_chunk(0, 0);
    while dimension.tick().is_empty() {
        std::thread::yield_now();
    }
    dimension
}

pub(crate) fn spawn_level(world: &mut World, dimension: Dimension) -> Entity {
    let level = {
        let level = world.spawn(Level::in_memory("test", 0)).id();
        world.insert_resource(DefaultLevel(level));
        level
    };
    world.spawn((dimension, InLevel(level)));
    level
}
