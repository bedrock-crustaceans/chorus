use super::hopper::{Collection, TransferCooldown};
use super::table::RedstoneBlocks;
use super::tests::{Device, Sim, above, at, flat_dimension, store_block_entity, vanilla_dispatch};
use crate::block::BlockId;
use crate::block::component::hopper_component::HopperComponent;
use crate::block::component::inventory_component::InventoryComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntityPlugin, BlockEntityTickPlugin, block_entity_at, reconcile_block_entities, refresh_block_entities, stored_block_entities, track_block_entity_chunks};
use crate::level::block_tick::{BlockTicks, TickLimits};
use crate::level::generator::dimension::Dimension;
use crate::level::{InLevel, Level};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bevy_ecs::prelude::{Entity, Mut};
use bevy_ecs::system::RunSystemOnce;
use chorus_game::inventory::container::{BlockContainerChanged, Container};
use chorus_vanilla_data::block_id;
use glam::IVec3;
use std::time::Instant;

const SIDE: i32 = 12;
const COLUMN_OFFSETS: [(i32, i32); 4] = [(2, 2), (2, 10), (10, 2), (10, 10)];
const TICKS: usize = 300;
const EDIT_ROUNDS: usize = 40;

fn columns() -> impl Iterator<Item = IVec3> {
    (0..SIDE).flat_map(|cx| (0..SIDE).flat_map(move |cz| COLUMN_OFFSETS.iter().map(move |&(x, z)| at(cx * 16 + x, cz * 16 + z))))
}

fn stored_chest(position: IVec3) -> nbtx::Compound {
    let mut tag = nbtx::Compound::new();
    tag.insert("id".into(), nbtx::Value::String("Chest".into()));
    tag.insert("isMovable".into(), nbtx::Value::Byte(1));
    tag.insert("x".into(), nbtx::Value::Int(position.x));
    tag.insert("y".into(), nbtx::Value::Int(position.y));
    tag.insert("z".into(), nbtx::Value::Int(position.z));
    tag
}

fn micros(started: Instant, divisor: usize) -> f64 {
    started.elapsed().as_nanos() as f64 / 1000.0 / divisor as f64
}

#[test]
#[ignore = "run with: cargo test --release -p chorus_redstone --lib -- --ignored block_entity_throughput --nocapture"]
fn block_entity_throughput() {
    let registry = {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        blocks
    };
    let chest = registry.get_block_id(block_id::CHEST).unwrap();
    let hopper_block = Sim::new().block_of(&Device::new(block_id::HOPPER).with("toggle_bit", false).facing(BlockFace::Down));
    let mut level = flat_dimension(&registry);
    for x in 0..SIDE {
        for z in 0..SIDE {
            level.request_chunk(x, z);
        }
    }
    while level.loaded_chunks().count() < (SIDE * SIDE) as usize {
        level.tick();
        std::thread::yield_now();
    }
    for (index, bottom) in columns().enumerate() {
        let (middle, top) = (above(bottom), above(above(bottom)));
        assert!(level.set_block(top.into(), 0, chest));
        assert!(level.set_block(middle.into(), 0, hopper_block));
        assert!(level.set_block(bottom.into(), 0, chest));
        if index % 2 == 0 {
            store_block_entity(&mut level, top, stored_chest(top));
        }
    }
    let mut app = bevy_app::App::new();
    app.add_message::<BlockContainerChanged>()
        .add_message::<crate::world::strike::BlockStruck>()
        .add_message::<chorus_game::inventory::window::ContainerViewed>()
        .add_message::<Collection>()
        .add_plugins((
            BlockEntityPlugin::<InventoryComponent, Container>::new(Container::load, Container::save),
            BlockEntityPlugin::<HopperComponent, TransferCooldown>::new(TransferCooldown::load, TransferCooldown::save),
            BlockEntityTickPlugin::<TransferCooldown>::new(super::hopper::transfer),
        ));
    let mut world = std::mem::take(app.world_mut());
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    world.run_system_once(RecipeRegistry::init).expect("recipe registry loads");
    world.insert_resource(RedstoneBlocks::from_registry(&registry, &vanilla_dispatch()));
    world.insert_resource(registry);
    let owner = world.spawn(Level::in_memory("bench", 0)).id();
    let dimension: Entity = world.spawn((level, InLevel(owner))).id();

    let started = Instant::now();
    track_block_entity_chunks(&mut world);
    let loaded = micros(started, 1);
    let count = columns().count();
    println!(
        "BEBENCH load {} chunks {} block entities {:.0} us total {:.2} us per block entity",
        SIDE * SIDE,
        count * 3,
        loaded,
        loaded / (count * 3) as f64
    );

    let stone = ItemStack {
        id: world.resource::<ItemRegistry>().get("minecraft:stone").unwrap(),
        count: 64,
        ..ItemStack::default()
    };
    for top in columns().map(|bottom| above(above(bottom))) {
        let source = block_entity_at(&world, crate::level::DimensionId(0), top).expect("a chest entity");
        world.get_mut::<Container>(source).unwrap().slots.set(0, stone.clone());
    }

    let started = Instant::now();
    for _ in 0..TICKS {
        reconcile_block_entities(&mut world);
        refresh_block_entities(&mut world);
    }
    println!("BEBENCH idle reconcile+refresh {:.2} us per game tick", micros(started, TICKS));

    let mut random = 7u64;
    let started = Instant::now();
    for _ in 0..TICKS {
        world.resource_scope(|world, mut ticks: Mut<BlockTicks>| {
            ticks.run(world, dimension, TickLimits::scheduled(std::num::NonZeroUsize::new(1).unwrap()), &mut random);
        });
        reconcile_block_entities(&mut world);
        refresh_block_entities(&mut world);
        world.get_mut::<Dimension>(dimension).unwrap().tick();
    }
    println!("BEBENCH hopper ticks {} hoppers {:.2} us per game tick", count, micros(started, TICKS));

    let started = Instant::now();
    for round in 0..EDIT_ROUNDS {
        let block = if round % 2 == 0 { chest } else { BlockId(world.resource::<BlockRegistry>().air().raw()) };
        for position in columns().map(|bottom| bottom + IVec3::new(1, 0, 0)) {
            world.get_mut::<Dimension>(dimension).unwrap().set_block(position.into(), 0, block);
        }
        reconcile_block_entities(&mut world);
        refresh_block_entities(&mut world);
    }
    println!("BEBENCH edits {:.2} us per block change", micros(started, EDIT_ROUNDS * count));

    let started = Instant::now();
    let mut saved = 0;
    for _ in 0..20 {
        saved = stored_block_entities(&mut world, dimension, |_| true).values().map(Vec::len).sum::<usize>();
    }
    println!("BEBENCH save {} block entities {:.0} us per full save", saved, micros(started, 20));
    let held: u32 = columns()
        .map(|bottom| {
            let entity = block_entity_at(&world, crate::level::DimensionId(0), bottom).expect("bottom chest");
            world.get::<Container>(entity).unwrap().slots.slots().iter().map(|stack| u32::from(stack.count)).sum::<u32>()
        })
        .sum();
    println!("BEBENCH digest moved {held}");
}
