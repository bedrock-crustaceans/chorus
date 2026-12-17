use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, TickLimits};
use crate::level::generator::dimension::Dimension;
use crate::level::{InLevel, Level};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::tests::flat_dimension_on;
use crate::world::behavior::{BlockBehaviorPlugin, BlockUpdates, run_neighbor_updates};
use bevy_app::App;
use bevy_ecs::prelude::{Entity, Mut, World};
use std::time::Instant;

const CHUNKS: i32 = 8;
const GROUND: i32 = 3;
const ROUNDS: usize = 5;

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
            let block = dimension.get_block(BlockPos::new(x, GROUND + 1, z), 0).map_or(0, |block| block.raw());
            hash = (hash ^ block as u32 as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

fn drain(world: &mut World, entity: Entity, random: &mut u64) -> usize {
    let mut processed = 0;
    loop {
        while !world.resource::<BlockUpdates>().is_empty() {
            processed += world.resource::<BlockUpdates>().len().min(1024);
            run_neighbor_updates(world);
        }
        if world.get::<Dimension>(entity).expect("the dimension").pending_ticks() == 0 {
            return processed;
        }
        world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
            ticks.run(world, entity, TickLimits::scheduled(LevelConfig::default().scheduled_ticks_per_chunk), random);
        });
        if world.get::<Dimension>(entity).expect("the dimension").pending_ticks() == 0 && world.resource::<BlockUpdates>().is_empty() {
            return processed;
        }
    }
}

fn fill(world: &mut World, entity: Entity, block: crate::block::BlockId) {
    let id = world.get::<Dimension>(entity).expect("the dimension").id();
    for x in 0..CHUNKS * 16 {
        for z in 0..CHUNKS * 16 {
            let pos = BlockPos::new(x, GROUND + 1, z);
            world.get_mut::<Dimension>(entity).expect("the dimension").set_block(pos, 0, block);
            world.resource_mut::<BlockUpdates>().notify(id, pos.into());
        }
    }
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_vanilla --lib -- --ignored neighbor_update_throughput --nocapture"]
fn neighbor_update_throughput() {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let mut dimension = flat_dimension_on(&blocks, "minecraft:dirt");
    load(&mut dimension);
    let fence = blocks.get_block_id("minecraft:oak_fence").expect("fence");
    let air = blocks.air();
    let mut app = App::new();
    app.insert_resource(blocks)
        .add_message::<crate::level::BlockUpdated>()
        .add_message::<crate::block_edit::BlockDestroyed>()
        .add_plugins(BlockBehaviorPlugin);
    let world = app.world_mut();
    let level = world.spawn(Level::in_memory("bench", 0)).id();
    let entity = world.spawn((dimension, InLevel(level))).id();
    let mut random = 1;
    let mut processed = 0;
    let started = Instant::now();
    for round in 0..ROUNDS {
        fill(world, entity, if round % 2 == 0 { fence } else { air });
        processed += drain(world, entity, &mut random);
    }
    let elapsed = started.elapsed();
    println!(
        "NEIGHBORBENCH rounds {ROUNDS} updates {processed} total {:.1} ms, {:.1} ns per update, digest {:x}",
        elapsed.as_secs_f64() * 1000.0,
        elapsed.as_secs_f64() * 1e9 / processed as f64,
        digest(world.get::<Dimension>(entity).expect("the dimension"))
    );
}
