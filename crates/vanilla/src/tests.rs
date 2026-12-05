use crate::level::dimension_type::DimensionType;
use crate::level::level::Level;
use crate::registry::block_registry::BlockRegistry;
use chorus_worldgen::flat::{FlatGenerator, FlatLayer};

pub(crate) fn flat_level(blocks: &BlockRegistry) -> Level {
    flat_level_on(blocks, "minecraft:stone")
}

pub(crate) fn flat_level_on(blocks: &BlockRegistry, top: &str) -> Level {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    let mut level = Level::in_memory("test", 0);
    let dimension = level.insert_dimension(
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
    level
}
