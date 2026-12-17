use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, TickLimits};
use crate::level::generator::dimension::Dimension;
use crate::level::{InLevel, Level};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::tests::flat_dimension;
use crate::world::behavior::BlockBehaviorPlugin;
use bevy_app::App;
use bevy_ecs::prelude::Mut;
use glam::IVec3;
use std::time::Instant;

const CHUNKS: i32 = 16;
const SPACING: i32 = 4;
const SURFACE: i32 = -60;
const DROP: i32 = 10;
const TICKS: usize = 300;

fn sources() -> impl Iterator<Item = IVec3> {
    let per_side = CHUNKS * 16 / SPACING;
    (0..per_side).flat_map(move |x| (0..per_side).map(move |z| IVec3::new(x * SPACING + SPACING / 2, SURFACE + DROP, z * SPACING + SPACING / 2)))
}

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
            for y in SURFACE - 1..=SURFACE + DROP {
                for layer in 0..2 {
                    let block = dimension.get_block(BlockPos::new(x, y, z), layer).map_or(0, |block| block.raw());
                    hash = (hash ^ block as u32 as u64).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
    }
    hash
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_vanilla --lib -- --ignored water_flow_throughput --nocapture"]
fn water_flow_throughput() {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let mut dimension = flat_dimension(&blocks);
    load(&mut dimension);
    let water = blocks.get_block_id("minecraft:water").expect("water");
    let mut released = 0;
    for pos in sources() {
        assert!(dimension.set_block(pos.into(), 0, water));
        assert!(dimension.schedule_block_tick(&blocks, pos, water, 5, 0));
        released += 1;
    }
    let mut app = App::new();
    app.insert_resource(blocks).add_plugins(BlockBehaviorPlugin);
    let world = app.world_mut();
    let level = world.spawn(Level::in_memory("bench", 0)).id();
    let entity = world.spawn((dimension, InLevel(level))).id();
    let mut random = 1;
    let mut processed = 0;
    let started = Instant::now();
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
        for _ in 0..TICKS {
            ticks.run(world, entity, TickLimits::scheduled(LevelConfig::default().scheduled_ticks_per_chunk), &mut random);
            processed += world.get::<Dimension>(entity).expect("the dimension").due_ticks().count();
        }
    });
    let elapsed = started.elapsed();
    let dimension = world.get::<Dimension>(entity).expect("the dimension");
    println!(
        "WATERBENCH sources {released} game ticks {TICKS} block ticks {processed} total {:.1} ms, {:.3} ms per game tick, {:.0} ns per block tick, pending {} digest {:x}",
        elapsed.as_secs_f64() * 1000.0,
        elapsed.as_secs_f64() * 1000.0 / TICKS as f64,
        elapsed.as_nanos() as f64 / processed.max(1) as f64,
        dimension.pending_ticks(),
        digest(dimension)
    );
}
