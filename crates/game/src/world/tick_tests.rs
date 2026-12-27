use crate::block::BlockId;
use crate::block::state::block_state::BlockState;
use crate::core::config::LevelConfig;
use crate::level::block_tick::{BlockTicks, TickLimits};
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::{Dimension, Lighting};
use crate::level::generator::stock::void::VoidGenerator;
use crate::level::tick_world::TickChange;
use crate::level::{InLevel, Level};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::world::behavior::BlockBehaviorPlugin;
use bevy_app::App;
use bevy_ecs::prelude::{Entity, Mut};
use chorus_vanilla_data::block_id;
use chorus_vanilla_data::tick::{LAVA_LIQUID, WATER_LIQUID};
use glam::IVec3;

const SOURCE: IVec3 = IVec3::new(5, 10, 5);

struct TickWorld {
    app: App,
    dimension: Entity,
}

impl TickWorld {
    fn new(dimension_type: DimensionType) -> Self {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let generator = VoidGenerator {
            biome: 1,
            air_id: blocks.air().raw(),
            min_sub_chunk_y: dimension_type.min_sub_chunk_y(),
            sub_chunk_count: dimension_type.sub_chunk_count(),
        };
        let mut dimension = Dimension::new(dimension_type, generator);
        for x in -1..=1 {
            for z in -1..=1 {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.loaded_chunks().count() < 9 {
            dimension.tick();
            std::thread::yield_now();
        }
        let mut app = App::new();
        app.insert_resource(blocks).add_plugins(BlockBehaviorPlugin);
        let level = app.world_mut().spawn(Level::in_memory("test", 0)).id();
        let dimension = app.world_mut().spawn((dimension, InLevel(level))).id();
        Self { app, dimension }
    }

    fn overworld() -> Self {
        Self::new(DimensionType::Overworld)
    }

    fn registry(&self) -> &BlockRegistry {
        self.app.world().resource()
    }

    fn level(&self) -> &Dimension {
        self.app.world().get::<Dimension>(self.dimension).expect("the dimension")
    }

    fn level_mut(&mut self) -> Mut<'_, Dimension> {
        self.app.world_mut().get_mut::<Dimension>(self.dimension).expect("the dimension")
    }

    fn id(&self, identifier: &str) -> BlockId {
        self.registry().get_block_id(identifier).expect(identifier)
    }

    fn water(&self, depth: u8) -> BlockId {
        WATER_LIQUID.liquid_block(self.registry(), depth).expect("water")
    }

    fn lava(&self, depth: u8) -> BlockId {
        LAVA_LIQUID.liquid_block(self.registry(), depth).expect("lava")
    }

    fn put(&mut self, pos: IVec3, layer: usize, block: BlockId) {
        assert!(self.level_mut().set_block(pos.into(), layer, block));
    }

    fn at(&self, pos: IVec3) -> BlockId {
        self.level().get_block(pos.into(), 0).expect("loaded")
    }

    fn at_liquid_layer(&self, pos: IVec3) -> BlockId {
        self.level().get_block(BlockPos::from(pos), 1).expect("loaded")
    }

    fn tick(&mut self, pos: IVec3) -> Vec<TickChange> {
        self.level_mut().schedule_tick(pos, 1);
        let dimension = self.dimension;
        self.app
            .world_mut()
            .resource_scope(|world, mut ticks: Mut<BlockTicks>| ticks.run(world, dimension, TickLimits::scheduled(LevelConfig::default().scheduled_ticks_per_chunk), &mut 1))
    }

    fn random_tick(&mut self, pos: IVec3, seed: u64) -> Vec<TickChange> {
        let dimension = self.dimension;
        let mut random = seed;
        self.app
            .world_mut()
            .resource_scope(|world, mut ticks: Mut<BlockTicks>| ticks.run_random_at(world, dimension, &[pos], &mut random))
    }

    fn reset(&mut self, pos: IVec3, identifier: &str) {
        let block = self.id(identifier);
        self.level_mut().set_block(pos.into(), 0, block);
    }

    fn lit(mut self) -> Self {
        let table = std::sync::Arc::new(crate::level::light::LightTable::from_registry(self.registry()));
        self.level_mut().set_light_table(table);
        self.relight();
        self
    }

    fn relight(&mut self) {
        let mut level = self.level_mut();
        level.apply_light_changes();
        level.update_light(None);
    }

    fn enclose(&mut self, pos: IVec3) {
        for side in [IVec3::Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            self.reset(pos + side, block_id::STONE);
        }
    }

    fn spreads_within(&mut self, seeds: u64, target: IVec3) -> bool {
        (0..seeds).any(|seed| {
            self.reset(target, block_id::DIRT);
            self.random_tick(SOURCE, seed);
            self.at(target) == self.id(block_id::GRASS_BLOCK)
        })
    }

    fn scheduled(&self, pos: IVec3, delay: u64) -> bool {
        self.level().pending_ticks_in(pos.x >> 4, pos.z >> 4).iter().any(|tick| tick.pos == pos && tick.delay == delay)
    }

    fn written(changes: &[TickChange]) -> Vec<IVec3> {
        changes.iter().map(|change| change.pos).collect()
    }

    fn floor(&mut self, positions: impl IntoIterator<Item = IVec3>) {
        let stone = self.id(block_id::STONE);
        for pos in positions {
            self.put(pos, 0, stone);
        }
    }
}

#[test]
fn grass_dies_under_solid_blocks_and_spreads_to_open_dirt() {
    let mut world = TickWorld::overworld();
    world.reset(SOURCE, block_id::GRASS_BLOCK);
    world.reset(SOURCE + IVec3::Y, block_id::STONE);
    let changes = world.random_tick(SOURCE, 7);
    assert_eq!(world.at(SOURCE), world.id(block_id::DIRT));
    assert!(changes.iter().all(|change| change.notify), "random tick writes notify their neighbours");

    world.reset(SOURCE, block_id::GRASS_BLOCK);
    world.reset(SOURCE + IVec3::Y, block_id::AIR);
    assert!(world.spreads_within(200, SOURCE + IVec3::X));
}

#[test]
fn grass_dies_under_liquid_and_spreads_under_plants() {
    let mut world = TickWorld::overworld();
    world.reset(SOURCE, block_id::GRASS_BLOCK);
    let water = world.water(0);
    world.put(SOURCE + IVec3::Y, 0, water);
    world.random_tick(SOURCE, 7);
    assert_eq!(world.at(SOURCE), world.id(block_id::DIRT));

    world.reset(SOURCE, block_id::GRASS_BLOCK);
    world.reset(SOURCE + IVec3::Y, block_id::AIR);
    world.reset(SOURCE + IVec3::X + IVec3::Y, block_id::SHORT_GRASS);
    assert!(world.spreads_within(200, SOURCE + IVec3::X));
}

#[test]
fn grass_survives_dark_water_and_needs_light_to_spread() {
    let mut world = TickWorld::overworld().lit();
    world.reset(SOURCE, block_id::GRASS_BLOCK);
    let water = world.water(0);
    world.put(SOURCE + IVec3::Y, 0, water);
    world.enclose(SOURCE + IVec3::Y);
    world.relight();
    world.random_tick(SOURCE, 7);
    assert_eq!(world.at(SOURCE), world.id(block_id::GRASS_BLOCK));

    world.reset(SOURCE + IVec3::Y, block_id::AIR);
    world.relight();
    assert!(!world.spreads_within(200, SOURCE + IVec3::X + IVec3::NEG_Y), "too dark to spread");
    world.reset(SOURCE + IVec3::Y * 2, block_id::AIR);
    world.relight();
    assert!(world.spreads_within(200, SOURCE + IVec3::X + IVec3::NEG_Y), "spreads in daylight");
}

#[test]
fn a_world_without_lighting_knows_no_brightness_until_it_is_back() {
    let mut world = TickWorld::overworld().lit();
    let above = SOURCE + IVec3::Y;
    let lit = world.level_mut().raw_brightness(above);
    assert!(lit.is_some());
    let dimension = world.dimension;
    world.app.world_mut().entity_mut(dimension).remove::<Lighting>();
    world.reset(SOURCE, block_id::STONE);
    assert!(!world.level_mut().has_light_work());
    assert_eq!(world.level_mut().raw_brightness(above), None);
    assert!(world.level_mut().light_table().is_some());
    world.app.world_mut().entity_mut(dimension).insert(Lighting);
    world.relight();
    assert_eq!(world.level_mut().raw_brightness(above), lit);
}

#[test]
fn a_source_over_air_falls_and_schedules_the_new_cell() {
    let mut world = TickWorld::overworld();
    world.put(SOURCE, 0, world.water(0));
    let changes = world.tick(SOURCE);
    assert_eq!(TickWorld::written(&changes), vec![SOURCE + IVec3::NEG_Y]);
    assert_eq!(world.at(SOURCE + IVec3::NEG_Y), world.water(8));
    assert!(world.scheduled(SOURCE + IVec3::NEG_Y, 5));
}

#[test]
fn flow_into_a_container_fills_its_liquid_layer_and_keeps_the_block() {
    let mut world = TickWorld::overworld();
    let carpet = world.id("minecraft:blue_carpet");
    let target = SOURCE + IVec3::X;
    world.put(SOURCE, 0, world.water(0));
    world.put(target, 0, carpet);
    world.floor([SOURCE + IVec3::NEG_Y, target + IVec3::NEG_Y]);
    world.floor([IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z].map(|side| SOURCE + side + IVec3::NEG_Y));
    world.tick(SOURCE);
    assert_eq!(world.at(target), carpet);
    assert_eq!(world.at_liquid_layer(target), world.water(1));
}

#[test]
fn flow_into_a_non_container_replaces_the_block() {
    let mut world = TickWorld::overworld();
    let target = SOURCE + IVec3::X;
    world.put(SOURCE, 0, world.water(0));
    world.put(target, 0, world.id(block_id::TORCH));
    world.floor([SOURCE + IVec3::NEG_Y, target + IVec3::NEG_Y]);
    world.floor([IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z].map(|side| SOURCE + side + IVec3::NEG_Y));
    world.tick(SOURCE);
    assert_eq!(world.at(target), world.water(1));
    assert_eq!(world.at_liquid_layer(target), world.id(block_id::AIR));
}

#[test]
fn an_unfed_liquid_layer_drains_without_touching_the_block() {
    let mut world = TickWorld::overworld();
    let carpet = world.id("minecraft:blue_carpet");
    world.put(SOURCE, 0, carpet);
    world.put(SOURCE, 1, world.water(1));
    world.floor([SOURCE + IVec3::NEG_Y]);
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE), carpet);
    assert_eq!(world.at_liquid_layer(SOURCE), world.id(block_id::AIR));
}

#[test]
fn a_source_on_stone_spreads_sideways_to_the_next_depth() {
    let mut world = TickWorld::overworld();
    world.put(SOURCE, 0, world.water(0));
    world.floor([SOURCE + IVec3::NEG_Y]);
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE + IVec3::X), world.water(1));
    assert_eq!(world.at(SOURCE + IVec3::NEG_Z), world.water(1));
}

#[test]
fn ultrawarm_dimensions_speed_lava_up_and_leave_water_alone() {
    let mut world = TickWorld::new(DimensionType::Nether);
    world.put(SOURCE, 0, world.lava(0));
    world.floor([SOURCE + IVec3::NEG_Y]);
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE + IVec3::X), world.lava(1));
    assert!(world.scheduled(SOURCE + IVec3::X, 10));

    let mut normal = TickWorld::overworld();
    normal.put(SOURCE, 0, normal.lava(0));
    normal.floor([SOURCE + IVec3::NEG_Y]);
    normal.tick(SOURCE);
    assert_eq!(normal.at(SOURCE + IVec3::X), normal.lava(2));
    assert!(normal.scheduled(SOURCE + IVec3::X, 30));

    let mut water_world = TickWorld::new(DimensionType::Nether);
    water_world.put(SOURCE, 0, water_world.water(0));
    water_world.floor([SOURCE + IVec3::NEG_Y]);
    water_world.tick(SOURCE);
    assert!(water_world.scheduled(SOURCE + IVec3::X, 5));
}

#[test]
fn lava_touching_new_water_hardens() {
    let mut world = TickWorld::overworld();
    let lava_at = SOURCE + IVec3::new(2, -1, 0);
    world.put(lava_at, 0, world.lava(0));
    world.put(SOURCE + IVec3::X, 0, world.water(0));
    world.tick(SOURCE + IVec3::X);
    assert_eq!(world.at(lava_at), world.id(block_id::OBSIDIAN));
}

#[test]
fn magma_turns_the_water_above_it_into_a_bubble_column() {
    let mut world = TickWorld::overworld();
    world.put(SOURCE, 0, world.id(block_id::MAGMA));
    world.put(SOURCE + IVec3::Y, 0, world.water(0));
    world.put(SOURCE + IVec3::Y * 2, 0, world.water(0));
    let dragging = world.registry().get_block_id_with_states(block_id::BUBBLE_COLUMN, &[("drag_down", BlockState::Bool(true))]);
    world.tick(SOURCE);
    assert_eq!(Some(world.at(SOURCE + IVec3::Y)), dragging);
    assert_eq!(world.at(SOURCE + IVec3::Y * 2), world.water(0), "each segment grows the next one on its own tick");
    world.tick(SOURCE);
    assert_eq!(Some(world.at(SOURCE + IVec3::Y * 2)), dragging);
    let flowing = world.id(block_id::FLOWING_WATER);
    assert_eq!(world.at_liquid_layer(SOURCE + IVec3::Y), flowing);
    assert_eq!(world.at_liquid_layer(SOURCE + IVec3::Y * 2), flowing);
}

#[test]
fn flow_leaves_a_bubble_column_alone_because_it_holds_water() {
    let mut world = TickWorld::overworld();
    let target = SOURCE + IVec3::X;
    world.put(SOURCE, 0, world.water(0));
    world.put(target, 0, world.id(block_id::BUBBLE_COLUMN));
    world.put(target, 1, world.water(0));
    world.floor([SOURCE + IVec3::NEG_Y, target + IVec3::NEG_Y]);
    world.floor([IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z].map(|side| SOURCE + side + IVec3::NEG_Y));
    world.tick(SOURCE);
    assert_eq!(world.at(target), world.id(block_id::BUBBLE_COLUMN));
}

#[test]
fn falling_blocks_drop_to_the_surface() {
    let mut world = TickWorld::overworld();
    world.put(SOURCE + IVec3::Y * 10, 0, world.id(block_id::SAND));
    world.floor([SOURCE]);
    world.tick(SOURCE + IVec3::Y * 10);
    assert_eq!(world.at(SOURCE + IVec3::Y * 10), world.id(block_id::AIR));
    assert_eq!(world.at(SOURCE + IVec3::Y), world.id(block_id::SAND));
}

mod generated {
    use super::*;
    use chorus_worldgen::shared::hash::{FNV_OFFSET_BASIS, fnv1a_mix};
    use chorus_worldgen::{NetherGenerator, OverworldGenerator};
    use std::num::NonZeroUsize;

    const TICKS: usize = 300;
    const OVERWORLD_CENTRES: [(i32, i32); 8] = [(0, 0), (48, -100), (44, 200), (-36, 108), (-156, -92), (44, 52), (-92, -144), (100, 68)];
    const NETHER_ORDER: [(i32, i32); 10] = [(9, -10), (30, -8), (0, -13), (10, -8), (-4, -4), (0, 0), (-40, -4), (-12, -28), (12, 12), (-25, 18)];
    const NETHER_SEED: i64 = 899197117575234806;

    fn overworld_order() -> Vec<(i32, i32)> {
        OVERWORLD_CENTRES
            .iter()
            .flat_map(|&(cx, cz)| (-2..=2).flat_map(move |dx| (-2..=2).map(move |dz| (cx + dx, cz + dz))))
            .collect()
    }

    fn with_ring(order: &[(i32, i32)]) -> Vec<(i32, i32)> {
        let mut all: Vec<(i32, i32)> = order.iter().flat_map(|&(x, z)| (-1..=1).flat_map(move |dx| (-1..=1).map(move |dz| (x + dx, z + dz)))).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn generate(mut dimension: Dimension, order: &[(i32, i32)], prune: bool) -> Dimension {
        if !prune {
            dimension = dimension.without_tick_pruning();
        }
        let requested = with_ring(order);
        dimension.request_chunks(&requested);
        while requested.iter().any(|&(x, z)| dimension.get_chunk(x, z).is_none()) {
            dimension.tick();
            std::thread::yield_now();
        }
        dimension
    }

    fn digest(dimension: &Dimension, order: &[(i32, i32)]) -> u64 {
        let definition = dimension.definition();
        let mut total = FNV_OFFSET_BASIS;
        for &(chunk_x, chunk_z) in order {
            let chunk = dimension.get_chunk(chunk_x, chunk_z).expect("generated");
            for x in 0..16u8 {
                for z in 0..16u8 {
                    for y in definition.min_y..definition.min_y + definition.height {
                        for layer in 0..2 {
                            total = fnv1a_mix(total, chunk.get_block(x, y, z, layer).expect("inside the height range") as u32 as u64);
                        }
                    }
                }
            }
        }
        total
    }

    fn settle(make: impl Fn(&BlockRegistry) -> Dimension, order: &[(i32, i32)], prune: bool) -> (u64, u64, usize) {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let dimension = generate(make(&blocks), order, prune);
        let before = digest(&dimension, order);
        let mut app = App::new();
        app.insert_resource(blocks).add_plugins(BlockBehaviorPlugin);
        let entity = app.world_mut().spawn(dimension).id();
        app.world_mut().resource_scope(|world, mut ticks: Mut<BlockTicks>| {
            for _ in 0..=TICKS {
                ticks.run(world, entity, TickLimits::scheduled(NonZeroUsize::MAX), &mut 0);
            }
        });
        let dimension = app.world().get::<Dimension>(entity).expect("the dimension");
        (before, digest(dimension, order), dimension.pending_ticks())
    }

    fn assert_pruning_keeps_the_settled_world(name: &str, make: impl Fn(&BlockRegistry) -> Dimension, order: &[(i32, i32)]) {
        let pruned = settle(&make, order, true);
        let raw = settle(&make, order, false);
        println!("TICKDIGEST {name} pruned {pruned:x?} unpruned {raw:x?}");
        assert_eq!(pruned.0, raw.0);
        assert_ne!(pruned.0, pruned.1);
        assert_eq!(pruned.1, raw.1);
    }

    #[test]
    #[ignore = "run with: cargo test --release -p chorus_game --lib -- --ignored pruning --nocapture"]
    fn pruning_overworld_ticks_does_not_change_the_settled_world() {
        let make = |blocks: &BlockRegistry| Dimension::new(DimensionType::Overworld, OverworldGenerator::new(0, blocks).expect("the generator builds"));
        assert_pruning_keeps_the_settled_world("overworld", make, &overworld_order());
    }

    #[test]
    #[ignore = "run with: cargo test --release -p chorus_game --lib -- --ignored pruning --nocapture"]
    fn pruning_nether_ticks_does_not_change_the_settled_world() {
        let make = |blocks: &BlockRegistry| Dimension::new(DimensionType::Nether, NetherGenerator::new(NETHER_SEED, blocks));
        assert_pruning_keeps_the_settled_world("nether", make, &NETHER_ORDER);
    }
}
