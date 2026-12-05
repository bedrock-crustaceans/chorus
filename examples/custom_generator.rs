use chorus::core::schedule::Budget;
use chorus::level::chunk::Chunk;
use chorus::level::dimension_type::DimensionType;
use chorus::level::generator::dimension::{Dimension, Generator};
use chorus::level::generator::error::PhaseError;
use chorus::level::generator::phase::{Phase, PhaseContext};
use chorus::prelude::*;
use glam::IVec2;

struct FlatGenerator {
    air: i32,
    surface: i32,
    min_sub_chunk_y: i8,
    sub_chunk_count: usize,
}

impl Generator for FlatGenerator {
    type Terminal = FlatPhase;
}

struct FlatPhase;

impl Phase<FlatGenerator> for FlatPhase {
    type Output = Chunk;

    fn run(generator: &FlatGenerator, cell: IVec2, _inputs: &mut PhaseContext<FlatGenerator>) -> Result<Chunk, PhaseError> {
        let mut chunk = Chunk::new(cell.x, cell.y, generator.min_sub_chunk_y, generator.sub_chunk_count, generator.air, 1);
        for x in 0..16 {
            for z in 0..16 {
                chunk.set_block(x, 63, z, 0, generator.surface);
            }
        }
        Ok(chunk)
    }
}

fn flat(context: &mut GeneratorContext) -> FlatGenerator {
    FlatGenerator {
        air: context.blocks.air().raw(),
        surface: context.blocks.get_block_id("minecraft:grass_block").map_or(0, |id| id.raw()),
        min_sub_chunk_y: context.dimension_type.min_sub_chunk_y(),
        sub_chunk_count: context.dimension_type.sub_chunk_count(),
    }
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.build().disable::<VanillaGeneratorsPlugin>())
        .set_generator(DimensionType::Overworld, flat)
        .set_spawn_finder(DimensionType::Overworld, |_| |_: &mut Dimension, _: Budget| SpawnStep::Found(IVec3::new(0, 64, 0)))
        .set_seed_parser(|text| text.bytes().fold(7_i64, |hash, byte| hash.wrapping_mul(31).wrapping_add(i64::from(byte))))
        .run();
}
