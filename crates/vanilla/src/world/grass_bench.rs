use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, TickLimits};
use crate::level::generator::dimension::Dimension;
use crate::level::light::LightTable;
use crate::level::tick::tick_offsets;
use crate::level::{InLevel, Level};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::tests::flat_dimension_on;
use crate::world::behavior::{BlockBehaviorPlugin, MAX_RANDOM_TICKS_PER_TICK};
use bevy_app::App;
use bevy_ecs::prelude::Mut;
use std::sync::Arc;
use std::time::Instant;

const CHUNKS: i32 = 16;
const SPACING: i32 = 8;
const GROUND: i32 = 3;
const SPEED: i32 = 24;
const TICKS: usize = 300;

fn load(dimension: &mut Dimension) {
    for x in -1..=CHUNKS {
        for z in -1..=CHUNKS {
            dimension.request_chunk(x, z);
        }
    }
    while dimension.loaded_chunks().count() < ((CHUNKS + 2) * (CHUNKS + 2)) as usize {
        dimension.tick();
        std::thread::yield_now();
    }
}

fn digest(dimension: &Dimension) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for x in 0..CHUNKS * 16 {
        for z in 0..CHUNKS * 16 {
            let block = dimension.get_block(BlockPos::new(x, GROUND, z), 0).map_or(0, |block| block.raw());
            hash = (hash ^ block as u32 as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_vanilla --lib -- --ignored grass_spread_throughput --nocapture"]
fn grass_spread_throughput() {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let mut dimension = flat_dimension_on(&blocks, "minecraft:dirt");
    load(&mut dimension);
    dimension.set_tick_area(&[((CHUNKS / 2, CHUNKS / 2), tick_offsets(CHUNKS / 2))]);
    let grass = blocks.get_block_id("minecraft:grass_block").expect("grass");
    for x in (0..CHUNKS * 16).step_by(SPACING as usize) {
        for z in (0..CHUNKS * 16).step_by(SPACING as usize) {
            assert!(dimension.set_block(BlockPos::new(x, GROUND, z), 0, grass));
        }
    }
    dimension.set_light_table(Arc::new(LightTable::from_registry(&blocks)));
    dimension.update_light(None);
    let mut app = App::new();
    app.insert_resource(blocks).add_plugins(BlockBehaviorPlugin);
    let world = app.world_mut();
    let level = world.spawn(Level::in_memory("bench", 0)).id();
    let entity = world.spawn((dimension, InLevel(level))).id();
    let mut random = 1;
    let mut changes = 0;
    let started = Instant::now();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for _ in 0..TICKS {
            changes += ticks
                .run(
                    world,
                    entity,
                    TickLimits {
                        per_chunk: LevelConfig::default().scheduled_ticks_per_chunk,
                        random_speed: SPEED,
                        random_budget: MAX_RANDOM_TICKS_PER_TICK,
                    },
                    &mut random,
                )
                .len();
        }
    });
    let elapsed = started.elapsed();
    let dimension = world.get::<Dimension>(entity).expect("the dimension");
    println!(
        "GRASSBENCH speed {SPEED} game ticks {TICKS} changes {changes} total {:.1} ms, {:.3} ms per game tick, digest {:x}",
        elapsed.as_secs_f64() * 1000.0,
        elapsed.as_secs_f64() * 1000.0 / TICKS as f64,
        digest(dimension)
    );
}
