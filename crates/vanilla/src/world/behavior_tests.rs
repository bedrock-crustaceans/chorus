use crate::block::BlockId;
use crate::block::block_definition::BlockDefinition;
use crate::block::component::liquid_detection_component::LiquidType;
use crate::block::component::neighbor_reaction_component::NeighborReactionComponent;
use crate::block::state::block_state::BlockState;
use crate::block::tick::TickKind;
use crate::level::BlockUpdated;
use crate::level::DimensionId;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::ChunkEvent;
use crate::level::generator::dimension::Dimension;
use crate::level::tick_world::TickChange;
use crate::level::world_state::WorldState;
use crate::level::{DefaultLevel, InLevel, Level, levels};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::tests::flat_dimension;
use crate::world::behavior::*;
use crate::worldgen::flat::{FlatGenerator, FlatLayer};
use atomicow::CowArc;
use bevy_ecs::prelude::World;
use chorus_vanilla_data::tick::liquid as vanilla_liquid;
use glam::IVec3;
use std::collections::HashSet;

struct Fixture {
    level: Dimension,
    blocks: BlockRegistry,
    reactions: NeighborReactions,
    updates: BlockUpdates,
    rng: RandomTickRng,
}

fn load_surroundings(dimension: &mut Dimension) {
    for x in -1..=1 {
        for z in -1..=1 {
            dimension.request_chunk(x, z);
        }
    }
    while dimension.loaded_chunks().count() < 9 {
        dimension.tick();
        std::thread::yield_now();
    }
}

impl Fixture {
    fn new() -> Self {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = flat_dimension(&blocks);
        load_surroundings(&mut level);
        let mut reactions = NeighborReactions::default();
        crate::world::fluid::install(&mut reactions);
        crate::world::bed::install(&mut reactions);
        crate::world::scaffolding::install(&mut reactions);
        Self {
            level,
            blocks,
            reactions,
            updates: BlockUpdates::default(),
            rng: RandomTickRng::new(1),
        }
    }

    fn id(&self, identifier: &str) -> BlockId {
        self.blocks.get_block_id(identifier).expect(identifier)
    }

    fn at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        self.level.get_block(BlockPos::new(x, y, z), 0)
    }

    fn put(&mut self, position: IVec3, identifier: &str) {
        let id = self.id(identifier);
        assert!(self.level.set_block(position.into(), 0, id));
    }

    fn place(&mut self, position: IVec3, identifier: &str) {
        self.put(position, identifier);
        self.updates.notify(DimensionId(0), position);
    }

    fn process(&mut self) -> Vec<BlockUpdated> {
        process_block_behaviors(&mut self.level, &self.blocks, &self.reactions, &mut self.updates).changes
    }

    fn advance(&mut self) -> Vec<TickChange> {
        let dimension = &mut self.level;
        let changes = dimension.tick_scheduled(&self.blocks, self.rng.state_mut()).to_vec();
        for change in changes.iter().filter(|change| change.notify) {
            self.updates.notify(DimensionId(0), change.pos);
        }
        changes
    }

    fn step(&mut self) -> Vec<TickChange> {
        self.process();
        self.advance()
    }

    fn pending(&self) -> usize {
        self.level.pending_ticks()
    }

    fn schedule(&mut self, position: IVec3, delay: u64) -> bool {
        self.level.schedule_block_tick(&self.blocks, position, Some(delay))
    }

    fn random_ticks(&mut self, speed: i32) -> Vec<TickChange> {
        let dimension = &mut self.level;
        dimension.random_ticks(&self.blocks, speed, MAX_RANDOM_TICKS_PER_TICK, self.rng.state_mut()).to_vec()
    }
}

const TOWER: &str = "tower";

static TOWER_BLOCK: BlockDefinition = crate::block::const_block! {
    identifier: "test:tower",
    states: [],
    components: [NeighborReactionComponent::new(&[CowArc::Static(TOWER)])],
    permutations: [],
};

fn tower(context: &mut NeighborContext) {
    context.set_block(context.position + IVec3::Y, context.block);
}

#[test]
fn sand_over_air_falls_after_the_delay() {
    let mut fixture = Fixture::new();
    let sand = fixture.id("minecraft:sand");
    let air = fixture.id("minecraft:air");
    fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");

    fixture.step();
    assert_eq!(fixture.at(0, 10, 0), Some(sand), "waits for the scheduled tick");
    assert_eq!(fixture.pending(), 1);

    let changes = fixture.step();
    assert_eq!(fixture.at(0, 10, 0), Some(air));
    assert_eq!(fixture.at(0, 4, 0), Some(sand), "lands on the stone surface");
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().all(|change| change.notify));
}

#[test]
fn stacked_gravity_blocks_fall_together() {
    let mut fixture = Fixture::new();
    let gravel = fixture.id("minecraft:gravel");
    let powder = fixture.id("minecraft:white_concrete_powder");
    fixture.place(IVec3::new(0, 9, 0), "minecraft:gravel");
    fixture.place(IVec3::new(0, 10, 0), "minecraft:white_concrete_powder");

    for _ in 0..12 {
        fixture.step();
    }
    assert_eq!(fixture.at(0, 4, 0), Some(gravel));
    assert_eq!(fixture.at(0, 5, 0), Some(powder));
    assert_eq!(fixture.at(0, 9, 0), fixture.at(0, 10, 0));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn supported_gravity_block_stays() {
    let mut fixture = Fixture::new();
    let sand = fixture.id("minecraft:sand");
    fixture.place(IVec3::new(0, 4, 0), "minecraft:sand");
    for _ in 0..5 {
        fixture.step();
    }
    assert_eq!(fixture.at(0, 4, 0), Some(sand));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn flower_breaks_when_support_is_removed() {
    let mut fixture = Fixture::new();
    let poppy = fixture.id("minecraft:poppy");
    let air = fixture.id("minecraft:air");
    fixture.put(IVec3::new(0, 3, 0), "minecraft:grass_block");
    fixture.place(IVec3::new(0, 4, 0), "minecraft:poppy");
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(poppy), "supported flower stays");

    fixture.place(IVec3::new(0, 3, 0), "minecraft:air");
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
}

#[test]
fn dust_and_a_plate_pop_when_their_floor_cannot_hold_them() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.place(IVec3::new(0, 10, 0), "minecraft:stone");
    fixture.place(IVec3::new(0, 11, 0), "minecraft:redstone_wire");
    let top_slab = fixture
        .blocks
        .get_block_id_with_states("minecraft:spruce_slab", &[("minecraft:vertical_half", BlockState::from("top"))])
        .unwrap();
    let bottom_slab = fixture
        .blocks
        .get_block_id_with_states("minecraft:spruce_slab", &[("minecraft:vertical_half", BlockState::from("bottom"))])
        .unwrap();
    fixture.level.set_block(BlockPos::new(2, 10, 0), 0, top_slab);
    fixture.place(IVec3::new(2, 11, 0), "minecraft:stone_pressure_plate");
    assert!(
        process_block_behaviors(&mut fixture.level, &fixture.blocks, &fixture.reactions, &mut fixture.updates)
            .destroyed
            .is_empty()
    );

    fixture.place(IVec3::new(0, 10, 0), "minecraft:air");
    fixture.level.set_block(BlockPos::new(2, 10, 0), 0, bottom_slab);
    fixture.updates.notify(DimensionId(0), IVec3::new(2, 10, 0));
    let output = process_block_behaviors(&mut fixture.level, &fixture.blocks, &fixture.reactions, &mut fixture.updates);
    assert_eq!(fixture.at(0, 11, 0), Some(air));
    assert_eq!(fixture.at(2, 11, 0), Some(air));
    assert_eq!(output.destroyed.len(), 2);
}

#[test]
fn a_lever_pops_and_is_reported_when_its_support_is_removed() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let lever = fixture
        .blocks
        .get_block_id_with_states("minecraft:lever", &[("lever_direction", BlockState::from("up_north_south")), ("open_bit", BlockState::Bool(false))])
        .unwrap();
    let stone = fixture.id("minecraft:stone");
    fixture.level.set_block(BlockPos::new(0, 3, 0), 0, stone);
    assert!(fixture.level.set_block(BlockPos::new(0, 4, 0), 0, lever));
    fixture.updates.notify(DimensionId(0), IVec3::new(0, 4, 0));
    assert!(
        process_block_behaviors(&mut fixture.level, &fixture.blocks, &fixture.reactions, &mut fixture.updates)
            .destroyed
            .is_empty()
    );
    assert_eq!(fixture.at(0, 4, 0), Some(lever), "a supported lever stays");

    fixture.place(IVec3::new(0, 3, 0), "minecraft:air");
    let output = process_block_behaviors(&mut fixture.level, &fixture.blocks, &fixture.reactions, &mut fixture.updates);
    assert_eq!(fixture.at(0, 4, 0), Some(air));
    assert_eq!(output.destroyed.len(), 1);
    assert_eq!(output.destroyed[0].block_id, lever);
}

#[test]
fn flower_on_a_block_its_filter_rejects_breaks() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.place(IVec3::new(0, 4, 0), "minecraft:poppy");
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
}

#[test]
fn a_bed_half_breaks_when_its_partner_is_gone() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let half = |head: bool| {
        fixture
            .blocks
            .get_block_id_with_states(
                "minecraft:bed",
                &[("direction", BlockState::Int(0)), ("head_piece_bit", BlockState::Bool(head)), ("occupied_bit", BlockState::Bool(false))],
            )
            .unwrap()
    };
    let (foot, head) = (half(false), half(true));
    let dimension = &mut fixture.level;
    assert!(dimension.set_block(BlockPos::new(0, 4, 0), 0, foot));
    assert!(dimension.set_block(BlockPos::new(0, 4, 1), 0, head));
    fixture.updates.notify(DimensionId(0), IVec3::new(0, 4, 0));
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(foot), "an intact bed stays");

    fixture.place(IVec3::new(0, 4, 1), "minecraft:air");
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
}

#[test]
fn stale_scheduled_tick_is_ignored() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.place(IVec3::new(0, 10, 0), "minecraft:sand");
    fixture.step();
    fixture.put(IVec3::new(0, 10, 0), "minecraft:air");
    fixture.step();
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn a_position_is_scheduled_once_and_needs_a_tick_component() {
    let mut fixture = Fixture::new();
    let position = IVec3::new(1, 10, 1);
    fixture.put(position, "minecraft:sand");
    assert!(fixture.schedule(position, 4));
    assert!(!fixture.schedule(position, 9));
    assert!(!fixture.schedule(IVec3::new(2, 10, 1), 4), "air has no tick component");
    assert_eq!(fixture.pending(), 1);
}

#[test]
fn a_tick_scheduled_for_another_block_type_is_dropped() {
    let mut fixture = Fixture::new();
    let gravel = fixture.id("minecraft:gravel");
    let position = IVec3::new(1, 10, 1);
    fixture.put(position, "minecraft:sand");
    assert!(fixture.schedule(position, 1));
    fixture.put(position, "minecraft:gravel");
    fixture.step();
    fixture.step();
    assert_eq!(fixture.at(1, 10, 1), Some(gravel));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn another_block_type_replaces_the_pending_tick() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let position = IVec3::new(1, 10, 1);
    fixture.put(position, "minecraft:sand");
    assert!(fixture.schedule(position, 50));
    fixture.put(position, "minecraft:gravel");
    assert!(fixture.schedule(position, 1));
    assert_eq!(fixture.pending(), 1);
    fixture.step();
    fixture.step();
    assert_eq!(fixture.at(1, 10, 1), Some(air));
}

#[test]
fn scheduled_blocks_outside_the_tick_area_wait_for_it() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let position = IVec3::new(1, 10, 1);
    fixture.level.set_tick_area(&[(5, 5)], 1);
    fixture.put(position, "minecraft:sand");
    fixture.schedule(position, 1);
    for _ in 0..5 {
        fixture.step();
    }
    assert_eq!(fixture.pending(), 1);
    assert_ne!(fixture.at(1, 10, 1), Some(air));

    fixture.level.set_tick_area(&[(0, 0)], 1);
    fixture.step();
    assert_eq!(fixture.at(1, 10, 1), Some(air));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn neighbor_chains_stop_at_the_depth_limit() {
    let mut fixture = Fixture::new();
    fixture.blocks.register(&TOWER_BLOCK);
    fixture.reactions.register(TOWER, tower);
    let glass = fixture.id("test:tower");
    let air = fixture.id("minecraft:air");
    let origin = IVec3::new(0, 4, 0);
    fixture.place(origin, "test:tower");

    fixture.step();

    let top = origin.y + 2 * (MAX_NEIGHBOR_DEPTH as i32 + 1);
    assert_eq!(fixture.at(0, top, 0), Some(glass), "the self and above entries of the last allowed depth still place");
    assert_eq!(fixture.at(0, top + 1, 0), Some(air), "deeper updates are dropped");
}

#[test]
fn neighbor_update_budget_leaves_the_rest_queued() {
    let mut fixture = Fixture::new();
    for index in 0..(MAX_NEIGHBOR_UPDATES_PER_TICK / 7 + 5) {
        fixture.updates.notify(DimensionId(0), IVec3::new(0, 20 + index as i32, 0));
    }
    let queued = fixture.updates.len();
    fixture.step();
    assert_eq!(fixture.updates.len(), queued - MAX_NEIGHBOR_UPDATES_PER_TICK);
}

fn flat_generator(blocks: &BlockRegistry) -> FlatGenerator {
    FlatGenerator {
        layers: vec![FlatLayer {
            block_id: blocks.get_block_id("minecraft:stone").unwrap().raw(),
            height: 4,
        }],
        biome: 1,
        air_id: blocks.air().raw(),
        min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
        sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
    }
}

fn storage_world(path: &std::path::Path, blocks: &BlockRegistry, world_ticks: i64) -> World {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let (level, state) = Level::open(path, "test", 0, blocks, 4);
    let mut world = World::new();
    let level = {
        let level = world.spawn((level, WorldState { world_ticks, ..state })).id();
        world.insert_resource(DefaultLevel(level));
        level
    };
    world.spawn((Dimension::new(DimensionType::Overworld, flat_generator(blocks)), InLevel(level)));
    load_surroundings(&mut levels::dimension_mut(&mut world, DimensionId(0)).unwrap());
    world
}

fn grass_field(fixture: &mut Fixture) {
    for x in 0..8 {
        fixture.put(IVec3::new(x, 4, 0), "minecraft:grass_block");
        fixture.put(IVec3::new(x, 4, 1), "minecraft:dirt");
    }
}

#[test]
fn random_ticks_spread_grass_inside_the_tick_area_only() {
    let run = |seed: u64, area: (i32, i32)| {
        let mut fixture = Fixture::new();
        grass_field(&mut fixture);
        fixture.level.set_tick_area(&[area], 1);
        fixture.rng = RandomTickRng::new(seed);
        for _ in 0..20 {
            fixture.random_ticks(4096);
        }
        (0..8).map(|x| fixture.at(x, 4, 1)).collect::<Vec<_>>()
    };
    let grass = Some(Fixture::new().id("minecraft:grass_block"));
    assert_eq!(run(11, (0, 0)), run(11, (0, 0)), "reproducible from the seed");
    assert!(run(11, (0, 0)).contains(&grass), "dirt next to grass turns to grass");
    assert!(!run(11, (50, 50)).contains(&grass), "chunks outside the area do not tick");
}

#[test]
fn only_chunks_with_loaded_neighbours_are_tickable() {
    let mut fixture = Fixture::new();
    fixture.level.set_tick_area(&[(0, 0)], 1);
    let mut ticking = Vec::new();
    fixture.level.tickable_chunks(&mut ticking);
    assert_eq!(ticking, vec![(0, 0)]);
}

#[test]
fn chunk_events_and_candidate_unloading_follow_the_loaded_set() {
    let mut fixture = Fixture::new();
    let dimension = &mut fixture.level;
    let events = dimension.chunk_events_since(0).unwrap().to_vec();
    assert!(events.contains(&ChunkEvent::Loaded(0, 0)));
    let cursor = dimension.chunk_event_cursor();
    let mut candidates = HashSet::from([(0, 0), (500, 500)]);
    let report = dimension.unload_candidates(&mut candidates, |_, _| false, 8);
    assert_eq!(report.unloaded, 1);
    assert!(candidates.is_empty());
    assert!(dimension.get_chunk(0, 0).is_none());
    assert_eq!(dimension.chunk_events_since(cursor).unwrap(), [ChunkEvent::Unloaded(0, 0)]);
}

#[test]
fn unloading_a_chunk_forgets_its_ticks() {
    let mut fixture = Fixture::new();
    let dimension = &mut fixture.level;
    dimension.schedule_tick(IVec3::new(1, 10, 1), 5);
    dimension.schedule_tick(IVec3::new(40, 10, 1), 5);
    assert_eq!(dimension.pending_ticks(), 2);
    let mut candidates = HashSet::from([(0, 0)]);
    dimension.unload_candidates(&mut candidates, |_, _| false, 8);
    assert_eq!(fixture.pending(), 1);
    fixture.level.request_chunk(0, 0);
    while fixture.level.get_chunk(0, 0).is_none() {
        fixture.level.tick();
        std::thread::yield_now();
    }
    assert!(fixture.level.schedule_tick(IVec3::new(1, 10, 1), 5), "a reloaded chunk can be scheduled again");
}

#[test]
fn pending_ticks_survive_a_reload_with_their_remaining_delay() {
    let directory = std::env::temp_dir().join(format!("chorus_pending_ticks_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let sand = blocks.get_block_id("minecraft:sand").unwrap();
    let air = blocks.air();
    let position = IVec3::new(4, 9, 5);
    let mut random = 1;

    {
        let mut world = storage_world(&directory, &blocks, 100);
        let mut dimension = levels::dimension_mut(&mut world, DimensionId(0)).unwrap();
        assert!(dimension.set_block(position.into(), 0, sand));
        assert!(dimension.schedule_block_tick(&blocks, position, Some(130)));
        for _ in 0..10 {
            dimension.tick_scheduled(&blocks, &mut random);
        }
        assert_eq!(levels::unsaved_chunks(&mut world), 1);
        levels::save_levels_blocking(&mut world);
    }

    let mut world = storage_world(&directory, &blocks, 5000);
    let mut dimension = levels::dimension_mut(&mut world, DimensionId(0)).unwrap();
    assert_eq!(dimension.pending_ticks(), 1);
    for _ in 0..119 {
        dimension.tick_scheduled(&blocks, &mut random);
        assert_eq!(dimension.get_block(position.into(), 0), Some(sand));
    }
    dimension.tick_scheduled(&blocks, &mut random);
    assert_eq!(dimension.get_block(position.into(), 0), Some(air), "the sand falls after the remaining 120 ticks");
    drop(world);
    let _ = std::fs::remove_dir_all(&directory);
}

fn run_fluids(fixture: &mut Fixture, ticks: usize) {
    for _ in 0..ticks {
        fixture.process();
        let changed = fixture.advance();
        let dimension = &mut fixture.level;
        for change in changed {
            crate::world::fluid::wake_fluids_around_drain(dimension, &fixture.blocks, change.pos);
        }
    }
}

fn liquid_at(fixture: &Fixture, position: IVec3) -> Option<(LiquidType, u8)> {
    let liquid = crate::world::fluid::liquid_at(&fixture.level, &fixture.blocks, position)?;
    Some((liquid.flow.liquid.clone(), liquid.depth))
}

#[test]
fn a_placed_source_spreads_through_the_levels_fluid_ticks() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    fixture.place(origin, "minecraft:water");
    fixture.step();
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
    run_fluids(&mut fixture, 80);
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), Some((vanilla_liquid::WATER, 1)));
    assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), Some((vanilla_liquid::WATER, 7)));
    assert_eq!(liquid_at(&fixture, origin + IVec3::NEG_Z * 7), Some((vanilla_liquid::WATER, 7)));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn a_dimension_that_skips_fluid_ticks_keeps_its_water_where_it_was_placed() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    fixture.place(origin, "minecraft:water");
    for _ in 0..80 {
        fixture.process();
        let changes = fixture.level.tick_scheduled_except(&fixture.blocks, fixture.rng.state_mut(), &[TickKind::Fluid]).to_vec();
        for change in changes.iter().filter(|change| change.notify) {
            fixture.updates.notify(DimensionId(0), change.pos);
        }
    }
    assert_eq!(liquid_at(&fixture, origin), Some((vanilla_liquid::WATER, 0)));
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
    assert_eq!(liquid_at(&fixture, origin + IVec3::NEG_Y), None);
}

#[test]
fn a_pool_dries_up_after_the_source_is_removed() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    fixture.place(origin, "minecraft:water");
    run_fluids(&mut fixture, 80);
    fixture.place(origin, "minecraft:air");
    run_fluids(&mut fixture, 320);
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);
    assert_eq!(liquid_at(&fixture, origin + IVec3::X * 7), None);
}

#[test]
fn lava_next_to_water_turns_into_obsidian() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    let obsidian = fixture.id("minecraft:obsidian");
    fixture.place(origin, "minecraft:lava");
    fixture.place(origin + IVec3::X, "minecraft:water");
    run_fluids(&mut fixture, 60);
    assert_eq!(fixture.at(origin.x, origin.y, origin.z), Some(obsidian));
}

#[test]
fn bookshelves_around_an_enchanting_table_count_through_air_only() {
    use crate::world::enchanting::shelves::{LevelRunes, shelf_count};

    let mut fixture = Fixture::new();
    let table = IVec3::new(8, 10, 8);
    fixture.put(table, "minecraft:enchanting_table");
    for height in 0..2 {
        fixture.put(table + IVec3::new(2, height, 0), "minecraft:bookshelf");
        fixture.put(table + IVec3::new(-2, height, 0), "minecraft:bookshelf");
    }
    let count = |fixture: &Fixture| {
        shelf_count(
            &LevelRunes {
                level: &fixture.level,
                blocks: &fixture.blocks,
                dimension: DimensionId(0),
            },
            table,
        )
    };
    assert_eq!(count(&fixture), 4);

    fixture.put(table + IVec3::new(1, 1, 0), "minecraft:stone");
    assert_eq!(count(&fixture), 2);
}

fn scaffolding_state(fixture: &Fixture, x: i32, y: i32, z: i32) -> (i32, bool) {
    let block = fixture.at(x, y, z).unwrap();
    let permutation = fixture.blocks.get_permutation(block).unwrap();
    assert_eq!(permutation.get_identifier(), "minecraft:scaffolding");
    let stability = match permutation.get_state_value("stability") {
        Some(BlockState::Int(stability)) => *stability,
        other => panic!("unexpected stability {other:?}"),
    };
    (stability, matches!(permutation.get_state_value("bottom"), Some(BlockState::Bool(true))))
}

#[test]
fn scaffolding_on_the_ground_is_stable_without_a_bottom() {
    let mut fixture = Fixture::new();
    fixture.place(IVec3::new(0, 4, 0), "minecraft:scaffolding");
    fixture.process();
    assert_eq!(scaffolding_state(&fixture, 0, 4, 0), (0, false));
}

#[test]
fn scaffolding_held_from_the_side_shows_its_bottom() {
    let mut fixture = Fixture::new();
    fixture.place(IVec3::new(0, 4, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(0, 5, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(1, 5, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(2, 5, 0), "minecraft:scaffolding");
    fixture.process();
    assert_eq!(scaffolding_state(&fixture, 0, 5, 0), (0, false), "stacked on scaffolding that stands on the ground");
    assert_eq!(scaffolding_state(&fixture, 1, 5, 0), (1, true));
    assert_eq!(scaffolding_state(&fixture, 2, 5, 0), (2, true));
}

#[test]
fn scaffolding_loses_its_bottom_when_a_scaffolding_fills_the_space_below() {
    let mut fixture = Fixture::new();
    fixture.place(IVec3::new(0, 4, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(0, 5, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(1, 5, 0), "minecraft:scaffolding");
    fixture.process();
    assert_eq!(scaffolding_state(&fixture, 1, 5, 0), (1, true));

    fixture.place(IVec3::new(1, 4, 0), "minecraft:scaffolding");
    fixture.process();
    assert_eq!(scaffolding_state(&fixture, 1, 4, 0), (0, false));
    assert_eq!(scaffolding_state(&fixture, 1, 5, 0), (0, false));
}

#[test]
fn scaffolding_restores_its_bottom_when_the_support_is_removed() {
    let mut fixture = Fixture::new();
    fixture.place(IVec3::new(0, 4, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(0, 5, 0), "minecraft:scaffolding");
    fixture.place(IVec3::new(1, 5, 0), "minecraft:scaffolding");
    fixture.process();
    fixture.place(IVec3::new(0, 4, 0), "minecraft:air");
    fixture.process();
    assert_eq!(scaffolding_state(&fixture, 0, 5, 0), (7, true));
    assert_eq!(scaffolding_state(&fixture, 1, 5, 0), (7, true));
}

const FENCE_SIDES: [&str; 4] = ["minecraft:connection_north", "minecraft:connection_east", "minecraft:connection_south", "minecraft:connection_west"];

impl Fixture {
    fn settle(&mut self) {
        for _ in 0..16 {
            if self.updates.is_empty() {
                return;
            }
            self.process();
        }
        panic!("block updates never settled");
    }

    fn place_id(&mut self, position: IVec3, id: BlockId) {
        assert!(self.level.set_block(position.into(), 0, id));
        self.updates.notify(DimensionId(0), position);
    }

    fn state_of(&self, position: IVec3, name: &str) -> BlockState {
        let id = self.at(position.x, position.y, position.z).expect("loaded");
        self.blocks.get_permutation(id).unwrap().get_state_value(name).cloned().expect(name)
    }

    fn joined(&self, position: IVec3) -> [bool; 4] {
        FENCE_SIDES.map(|side| self.state_of(position, side) == BlockState::Bool(true))
    }

    fn stairs(&self, identifier: &str, facing: i32, upside_down: bool) -> BlockId {
        self.blocks
            .get_block_id_with_states(identifier, &[("weirdo_direction", BlockState::Int(facing)), ("upside_down_bit", BlockState::Bool(upside_down))])
            .unwrap()
    }

    fn corner(&self, position: IVec3) -> String {
        match self.state_of(position, "minecraft:corner") {
            BlockState::Enum(value) => value.to_string(),
            other => panic!("unexpected corner state {other:?}"),
        }
    }
}

const ORIGIN: IVec3 = IVec3::new(0, 10, 0);

#[test]
fn a_fence_joins_a_fence_beside_it() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);

    fixture.place(ORIGIN + IVec3::X, "minecraft:spruce_fence");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false, true, false, false]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false, false, false, true]);
}

#[test]
fn a_fence_joins_a_solid_block_but_not_air() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::Z, "minecraft:stone");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false, false, true, false]);
}

#[test]
fn a_fence_does_not_join_the_other_fence_family_or_blocks_that_refuse_connections() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::X, "minecraft:nether_brick_fence");
    fixture.place(ORIGIN + IVec3::Z, "minecraft:oak_leaves");
    fixture.place(ORIGIN + IVec3::NEG_X, "minecraft:melon_block");
    fixture.place(ORIGIN + IVec3::NEG_Z, "minecraft:pumpkin");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false; 4]);
}

#[test]
fn a_fence_does_not_join_a_barrier() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::X, "minecraft:barrier");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);
}

#[test]
fn a_fence_joins_glass() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::X, "minecraft:glass");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false, true, false, false]);
}

#[test]
fn a_fence_joins_a_gate_only_across_its_open_sides() {
    let mut fixture = Fixture::new();
    let gate = |fixture: &Fixture, direction: &str| {
        fixture
            .blocks
            .get_block_id_with_states("minecraft:fence_gate", &[("minecraft:cardinal_direction", BlockState::from(direction))])
            .unwrap()
    };
    fixture.place(ORIGIN, "minecraft:oak_fence");
    let along = gate(&fixture, "north");
    fixture.place_id(ORIGIN + IVec3::X, along);
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false, true, false, false]);

    let across = gate(&fixture, "east");
    fixture.place_id(ORIGIN + IVec3::X, across);
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);
}

#[test]
fn removing_a_neighbour_clears_the_connection() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::X, "minecraft:oak_fence");
    fixture.place(ORIGIN + IVec3::NEG_Z, "minecraft:stone");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [true, true, false, false]);

    fixture.place(ORIGIN + IVec3::X, "minecraft:air");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [true, false, false, false]);
    fixture.place(ORIGIN + IVec3::NEG_Z, "minecraft:air");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);
}

#[test]
fn panes_join_panes_bars_glass_and_solid_blocks() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:glass_pane");
    fixture.place(ORIGIN + IVec3::X, "minecraft:iron_bars");
    fixture.place(ORIGIN + IVec3::NEG_X, "minecraft:red_stained_glass_pane");
    fixture.place(ORIGIN + IVec3::Z, "minecraft:glass");
    fixture.place(ORIGIN + IVec3::NEG_Z, "minecraft:stone");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [true, true, true, true]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false, false, false, true]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::NEG_X), [false, true, false, false]);
}

#[test]
fn panes_do_not_join_fences() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:glass_pane");
    fixture.place(ORIGIN + IVec3::X, "minecraft:oak_fence");
    fixture.settle();
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false; 4]);
}

impl Fixture {
    fn wall_arm(&self, position: IVec3, side: &str) -> String {
        match self.state_of(position, &format!("wall_connection_type_{side}")) {
            BlockState::Enum(value) => value.to_string(),
            other => panic!("unexpected wall state {other:?}"),
        }
    }

    fn wall_post(&self, position: IVec3) -> bool {
        self.state_of(position, "wall_post_bit") == BlockState::Bool(true)
    }
}

#[test]
fn a_wall_joins_walls_panes_and_full_blocks_but_not_fences() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::X, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::Z, "minecraft:glass_pane");
    fixture.place(ORIGIN + IVec3::NEG_X, "minecraft:stone");
    fixture.place(ORIGIN + IVec3::NEG_Z, "minecraft:oak_fence");
    fixture.settle();
    assert_eq!(fixture.wall_arm(ORIGIN, "east"), "short");
    assert_eq!(fixture.wall_arm(ORIGIN, "south"), "short");
    assert_eq!(fixture.wall_arm(ORIGIN, "west"), "short");
    assert_eq!(fixture.wall_arm(ORIGIN, "north"), "none");
}

#[test]
fn a_wall_arm_is_tall_when_a_block_above_reaches_into_it() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::X, "minecraft:cobblestone_wall");
    fixture.settle();
    assert_eq!(fixture.wall_arm(ORIGIN, "east"), "short");

    fixture.place(ORIGIN + IVec3::Y, "minecraft:stone");
    fixture.settle();
    assert_eq!(fixture.wall_arm(ORIGIN, "east"), "tall");
    assert_eq!(fixture.wall_arm(ORIGIN, "north"), "none");
}

#[test]
fn a_wall_has_a_post_unless_it_runs_straight() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:cobblestone_wall");
    fixture.settle();
    assert!(fixture.wall_post(ORIGIN), "a lone wall");

    fixture.place(ORIGIN + IVec3::X, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::NEG_X, "minecraft:cobblestone_wall");
    fixture.settle();
    assert!(!fixture.wall_post(ORIGIN), "a straight run");

    fixture.place(ORIGIN + IVec3::Z, "minecraft:cobblestone_wall");
    fixture.settle();
    assert!(fixture.wall_post(ORIGIN), "a junction");
}

#[test]
fn a_wall_under_a_wall_post_keeps_its_post() {
    let mut fixture = Fixture::new();
    fixture.place(ORIGIN, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::X, "minecraft:cobblestone_wall");
    fixture.place(ORIGIN + IVec3::NEG_X, "minecraft:cobblestone_wall");
    fixture.settle();
    assert!(!fixture.wall_post(ORIGIN));

    fixture.place(ORIGIN + IVec3::Y, "minecraft:cobblestone_wall");
    fixture.settle();
    assert!(fixture.wall_post(ORIGIN + IVec3::Y));
    assert!(fixture.wall_post(ORIGIN));
}

const SOUTH: i32 = 2;
const WEST: i32 = 1;
const NORTH: i32 = 3;
const EAST: i32 = 0;

fn offset(facing: i32) -> IVec3 {
    match facing {
        SOUTH => IVec3::Z,
        WEST => IVec3::NEG_X,
        NORTH => IVec3::NEG_Z,
        _ => IVec3::X,
    }
}

#[test]
fn stairs_take_outer_and_inner_corners_from_neighbouring_stairs_in_every_rotation() {
    let cases = [(SOUTH, EAST, WEST), (WEST, SOUTH, NORTH), (NORTH, WEST, EAST), (EAST, NORTH, SOUTH)];
    for upside_down in [false, true] {
        for (facing, left, right) in cases {
            for (neighbour_facing, ahead, expected) in [(left, true, "outer_left"), (right, true, "outer_right"), (left, false, "inner_left"), (right, false, "inner_right")] {
                let mut fixture = Fixture::new();
                let side = if ahead { offset(facing) } else { -offset(facing) };
                let own = fixture.stairs("minecraft:stone_stairs", facing, upside_down);
                let other = fixture.stairs("minecraft:stone_stairs", neighbour_facing, upside_down);
                fixture.place_id(ORIGIN + side, other);
                fixture.place_id(ORIGIN, own);
                fixture.settle();
                assert_eq!(fixture.corner(ORIGIN), expected, "facing {facing} neighbour {neighbour_facing} ahead {ahead} flipped {upside_down}");
            }
        }
    }
}

#[test]
fn stairs_stay_straight_beside_a_matching_stair_or_a_stair_of_the_other_half() {
    let mut fixture = Fixture::new();
    let own = fixture.stairs("minecraft:stone_stairs", SOUTH, false);
    let ahead = fixture.stairs("minecraft:stone_stairs", EAST, false);
    fixture.place_id(ORIGIN + IVec3::Z, ahead);
    fixture.place_id(ORIGIN + IVec3::NEG_X, own);
    fixture.place_id(ORIGIN, own);
    fixture.settle();
    assert_eq!(fixture.corner(ORIGIN), "none");

    let mut fixture = Fixture::new();
    let flipped = fixture.stairs("minecraft:stone_stairs", EAST, true);
    fixture.place_id(ORIGIN + IVec3::Z, flipped);
    fixture.place_id(ORIGIN, own);
    fixture.settle();
    assert_eq!(fixture.corner(ORIGIN), "none");
}

#[test]
fn a_stair_loses_its_corner_when_the_neighbour_is_removed() {
    let mut fixture = Fixture::new();
    let own = fixture.stairs("minecraft:stone_stairs", SOUTH, false);
    let ahead = fixture.stairs("minecraft:stone_stairs", EAST, false);
    fixture.place_id(ORIGIN, own);
    fixture.place_id(ORIGIN + IVec3::Z, ahead);
    fixture.settle();
    assert_eq!(fixture.corner(ORIGIN), "outer_left");

    fixture.place(ORIGIN + IVec3::Z, "minecraft:air");
    fixture.settle();
    assert_eq!(fixture.corner(ORIGIN), "none");
}

#[test]
fn recomputing_a_region_fixes_blocks_stored_without_their_shape() {
    let mut fixture = Fixture::new();
    fixture.put(ORIGIN, "minecraft:oak_fence");
    fixture.put(ORIGIN + IVec3::X, "minecraft:oak_fence");
    fixture.put(ORIGIN + IVec3::Y * 2, "minecraft:glass_pane");
    fixture.put(ORIGIN + IVec3::Y * 2 + IVec3::Z, "minecraft:iron_bars");
    let own = fixture.stairs("minecraft:stone_stairs", SOUTH, false);
    let ahead = fixture.stairs("minecraft:stone_stairs", EAST, false);
    assert!(fixture.level.set_block((ORIGIN + IVec3::Z * 6).into(), 0, own));
    assert!(fixture.level.set_block((ORIGIN + IVec3::Z * 7).into(), 0, ahead));
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);

    let changed = fixture.level.recompute_shapes(&fixture.blocks, ORIGIN - IVec3::ONE, ORIGIN + IVec3::new(2, 3, 8));
    assert_eq!(changed, 5);
    assert_eq!(fixture.joined(ORIGIN), [false, true, false, false]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false, false, false, true]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::Y * 2), [false, false, true, false]);
    assert_eq!(fixture.corner(ORIGIN + IVec3::Z * 6), "outer_left");
}
