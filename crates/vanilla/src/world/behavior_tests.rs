use crate::block::BlockId;
use crate::block::block_definition::BlockDefinition;
use crate::block::component::bed_component::BedComponent;
use crate::block::component::block_component::BlockComponent;
use crate::block::component::liquid_detection_component::LiquidType;
use crate::block::component::scaffolding_component::ScaffoldingComponent;
use crate::block::component::update_component::UpdateComponent;
use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockDestroyed, BlockEffect, BlockEffectRequest};
use crate::core::config::LevelConfig;
use crate::level::BlockUpdated;
use crate::level::DimensionId;
use crate::level::block_tick::{BlockTicks, ScheduledTickPlugin, TickCtx, TickLimits};
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::ChunkEvent;
use crate::level::generator::dimension::Dimension;
use crate::level::tick::tick_offsets;
use crate::level::tick_world::TickChange;
use crate::level::world_state::WorldState;
use crate::level::{DefaultLevel, InLevel, Level, LevelEventRequest, LevelSoundRequest, levels};
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::tests::flat_dimension;
use crate::world::behavior::*;
use crate::worldgen::flat::{FlatGenerator, FlatLayer};
use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, Mut, World};
use chorus_vanilla_data::tick::liquid as vanilla_liquid;
use glam::IVec3;
use std::collections::HashSet;

struct Fixture {
    app: App,
    dimension: Entity,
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

fn ticking_app(blocks: BlockRegistry) -> App {
    let mut app = App::new();
    app.insert_resource(blocks)
        .add_message::<BlockUpdated>()
        .add_message::<BlockDestroyed>()
        .add_message::<BlockEffectRequest>()
        .add_plugins((
            BlockBehaviorPlugin,
            ScheduledTickPlugin::<BedComponent>::new(crate::world::bed::break_without_partner),
            ScheduledTickPlugin::<ScaffoldingComponent>::new(crate::world::scaffolding::update_scaffolding),
        ));
    app
}

fn run_scheduled_ticks(world: &mut World, dimension: Entity, random: &mut u64) -> Vec<TickChange> {
    world.resource_scope(|world, mut ticks: Mut<BlockTicks>| ticks.run(world, dimension, TickLimits::scheduled(LevelConfig::default().scheduled_ticks_per_chunk), random))
}

impl Fixture {
    fn new() -> Self {
        Self::with(flat_dimension)
    }

    fn in_nether() -> Self {
        Self::with(|blocks| {
            bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
            Dimension::new(DimensionType::Nether, flat_generator(blocks, DimensionType::Nether))
        })
    }

    fn with(make: impl FnOnce(&BlockRegistry) -> Dimension) -> Self {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = make(&blocks);
        load_surroundings(&mut level);
        let mut app = ticking_app(blocks);
        let owner = app.world_mut().spawn(Level::in_memory("test", 0)).id();
        let dimension = app.world_mut().spawn((level, InLevel(owner))).id();
        Self {
            app,
            dimension,
            rng: RandomTickRng::new(1),
        }
    }

    fn blocks(&self) -> &BlockRegistry {
        self.app.world().resource()
    }

    fn level(&self) -> &Dimension {
        self.app.world().get::<Dimension>(self.dimension).expect("the dimension")
    }

    fn level_mut(&mut self) -> Mut<'_, Dimension> {
        self.app.world_mut().get_mut::<Dimension>(self.dimension).expect("the dimension")
    }

    fn with_level<R>(&mut self, run: impl FnOnce(&mut Dimension, &BlockRegistry) -> R) -> R {
        let dimension = self.dimension;
        self.app.world_mut().resource_scope(|world, blocks: Mut<BlockRegistry>| {
            let mut level = world.get_mut::<Dimension>(dimension).expect("the dimension");
            run(&mut level, &blocks)
        })
    }

    fn id(&self, identifier: &str) -> BlockId {
        self.blocks().get_block_id(identifier).expect(identifier)
    }

    fn at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        self.level().get_block(BlockPos::new(x, y, z), 0)
    }

    fn put(&mut self, position: IVec3, identifier: &str) {
        let id = self.id(identifier);
        assert!(self.level_mut().set_block(position.into(), 0, id));
    }

    fn updates(&mut self) -> Mut<'_, BlockUpdates> {
        self.app.world_mut().resource_mut::<BlockUpdates>()
    }

    fn place(&mut self, position: IVec3, identifier: &str) {
        self.put(position, identifier);
        let id = self.level().id();
        self.updates().notify(id, position);
    }

    fn behave(&mut self) -> Vec<BlockDestroyed> {
        let world = self.app.world_mut();
        run_neighbor_updates(world);
        world.resource_mut::<Messages<BlockDestroyed>>().drain().collect()
    }

    fn process(&mut self) {
        self.behave();
    }

    fn advance(&mut self) -> Vec<TickChange> {
        run_scheduled_ticks(self.app.world_mut(), self.dimension, self.rng.state_mut())
    }

    fn step(&mut self) -> Vec<TickChange> {
        self.process();
        self.advance()
    }

    fn pending(&self) -> usize {
        self.level().pending_ticks()
    }

    fn schedule(&mut self, position: IVec3, delay: u64) -> bool {
        let Some(block) = self.level().get_block(position.into(), 0) else { return false };
        if !self.app.world().resource::<BlockTicks>().takes_scheduled_ticks(self.blocks(), block) {
            return false;
        }
        self.level_mut().schedule_block_tick(position, block, delay, 0);
        true
    }

    fn random_ticks(&mut self, speed: i32) -> Vec<TickChange> {
        let Self { app, dimension, rng, .. } = self;
        let dimension = *dimension;
        app.world_mut().resource_scope(|world, mut ticks: Mut<BlockTicks>| {
            ticks.run(
                world,
                dimension,
                TickLimits {
                    per_chunk: LevelConfig::default().scheduled_ticks_per_chunk,
                    random_speed: speed,
                    random_budget: MAX_RANDOM_TICKS_PER_TICK,
                },
                rng.state_mut(),
            )
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Tower;

impl BlockComponent for Tower {}

static TOWER_BLOCK: BlockDefinition = crate::block::const_block! {
    identifier: "test:tower",
    states: [],
    components: [Tower, UpdateComponent::Instant],
    permutations: [],
};

fn tower(tick: &mut TickCtx, _: &Tower) {
    let (pos, block) = (tick.pos(), tick.id());
    tick.set(pos + IVec3::Y, 0, block);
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

fn steps_until(fixture: &mut Fixture, limit: usize, done: impl Fn(&Fixture) -> bool) -> Option<usize> {
    (1..=limit).find(|_| {
        fixture.step();
        done(fixture)
    })
}

#[test]
fn sand_falls_one_tick_after_the_block_below_changes() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.put(IVec3::new(0, 9, 0), "minecraft:stone");
    fixture.put(IVec3::new(0, 10, 0), "minecraft:sand");
    fixture.place(IVec3::new(0, 9, 0), "minecraft:air");
    assert_eq!(steps_until(&mut fixture, 5, |fixture| fixture.at(0, 10, 0) == Some(air)), Some(1));
}

#[test]
fn sand_falls_two_ticks_after_a_side_neighbour_changes() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.put(IVec3::new(0, 10, 0), "minecraft:sand");
    fixture.place(IVec3::new(1, 10, 0), "minecraft:stone");
    assert_eq!(steps_until(&mut fixture, 5, |fixture| fixture.at(0, 10, 0) == Some(air)), Some(2));
}

#[test]
fn coral_dies_out_of_water_and_lives_beside_it() {
    for (identifier, dead) in [
        ("minecraft:tube_coral", "minecraft:dead_tube_coral"),
        ("minecraft:tube_coral_block", "minecraft:dead_tube_coral_block"),
        ("minecraft:tube_coral_fan", "minecraft:dead_tube_coral_fan"),
    ] {
        let mut dry = Fixture::new();
        dry.put(IVec3::new(0, 5, 0), "minecraft:stone");
        dry.place(IVec3::new(0, 6, 0), identifier);
        let dead = dry.blocks().get_block_id(dead).unwrap();
        assert!(
            steps_until(&mut dry, 210, |fixture| fixture.blocks().same_block_type(fixture.at(0, 6, 0).unwrap(), dead)).is_some(),
            "{identifier}"
        );

        let mut wet = Fixture::new();
        wet.put(IVec3::new(0, 5, 0), "minecraft:stone");
        let water = wet.id("minecraft:water");
        wet.put(IVec3::new(0, 6, 0), identifier);
        assert!(wet.level_mut().set_block(BlockPos::new(0, 6, 0), 1, water));
        wet.place(IVec3::new(0, 6, 1), "minecraft:stone");
        let alive = wet.id(identifier);
        for _ in 0..210 {
            wet.step();
        }
        assert!(wet.blocks().same_block_type(wet.at(0, 6, 0).unwrap(), alive), "{identifier}");
    }
}

#[test]
fn coral_stays_alive_where_drying_is_switched_off() {
    let mut fixture = Fixture::new();
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<CoralDrying>();
    fixture.put(IVec3::new(0, 5, 0), "minecraft:stone");
    fixture.place(IVec3::new(0, 6, 0), "minecraft:tube_coral_block");
    let placed = fixture.at(0, 6, 0);
    for _ in 0..210 {
        fixture.step();
    }
    assert_eq!(fixture.at(0, 6, 0), placed);
}

#[test]
fn a_dripleaf_stem_breaks_with_its_head() {
    let mut fixture = Fixture::new();
    let head = fixture.id("minecraft:big_dripleaf");
    let head = fixture.blocks().with_state(head, "big_dripleaf_head", BlockState::Bool(true)).unwrap();
    let stem = fixture.blocks().with_state(head, "big_dripleaf_head", BlockState::Bool(false)).unwrap();
    fixture.put(IVec3::new(0, 5, 0), "minecraft:clay");
    fixture.level_mut().set_block(BlockPos::new(0, 6, 0), 0, stem);
    fixture.level_mut().set_block(BlockPos::new(0, 7, 0), 0, head);
    fixture.place(IVec3::new(0, 7, 0), "minecraft:air");
    let air = fixture.blocks().air();
    assert!(steps_until(&mut fixture, 5, |fixture| fixture.at(0, 6, 0) == Some(air)).is_some());
}

#[test]
fn a_redstone_torch_breaks_in_the_same_update_that_removes_its_floor() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    fixture.put(IVec3::new(0, 4, 0), "minecraft:stone");
    fixture.put(IVec3::new(0, 5, 0), "minecraft:redstone_torch");
    fixture.place(IVec3::new(0, 4, 0), "minecraft:air");
    let destroyed = fixture.behave();
    assert_eq!(fixture.at(0, 5, 0), Some(air));
    assert_eq!(destroyed.len(), 1);
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn lava_in_an_ultrawarm_dimension_wakes_ten_ticks_after_a_neighbour_changes() {
    let mut fixture = Fixture::in_nether();
    let origin = IVec3::new(8, 4, 8);
    assert_eq!(fixture.at(8, 3, 8), Some(fixture.id("minecraft:stone")));
    fixture.put(origin, "minecraft:lava");
    fixture.place(origin + IVec3::Z, "minecraft:stone");
    let woke = steps_until(&mut fixture, 40, |fixture| liquid_at(fixture, origin + IVec3::X).is_some());
    assert_eq!(woke, Some(10));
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
        .blocks()
        .get_block_id_with_states("minecraft:spruce_slab", &[("minecraft:vertical_half", BlockState::from("top"))])
        .unwrap();
    let bottom_slab = fixture
        .blocks()
        .get_block_id_with_states("minecraft:spruce_slab", &[("minecraft:vertical_half", BlockState::from("bottom"))])
        .unwrap();
    fixture.level_mut().set_block(BlockPos::new(2, 10, 0), 0, top_slab);
    fixture.place(IVec3::new(2, 11, 0), "minecraft:stone_pressure_plate");
    assert!(fixture.behave().is_empty());

    fixture.place(IVec3::new(0, 10, 0), "minecraft:air");
    fixture.level_mut().set_block(BlockPos::new(2, 10, 0), 0, bottom_slab);
    fixture.updates().notify(DimensionId(0), IVec3::new(2, 10, 0));
    let destroyed = fixture.behave();
    assert_eq!(fixture.at(0, 11, 0), Some(air));
    assert_eq!(fixture.at(2, 11, 0), Some(air));
    assert_eq!(destroyed.len(), 2);
}

#[test]
fn a_lever_pops_and_is_reported_when_its_support_is_removed() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let lever = fixture
        .blocks()
        .get_block_id_with_states("minecraft:lever", &[("lever_direction", BlockState::from("up_north_south")), ("open_bit", BlockState::Bool(false))])
        .unwrap();
    let stone = fixture.id("minecraft:stone");
    fixture.level_mut().set_block(BlockPos::new(0, 3, 0), 0, stone);
    assert!(fixture.level_mut().set_block(BlockPos::new(0, 4, 0), 0, lever));
    fixture.updates().notify(DimensionId(0), IVec3::new(0, 4, 0));
    assert!(fixture.behave().is_empty());
    assert_eq!(fixture.at(0, 4, 0), Some(lever), "a supported lever stays");

    fixture.place(IVec3::new(0, 3, 0), "minecraft:air");
    let destroyed = fixture.behave();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
    assert_eq!(destroyed.len(), 1);
    assert_eq!(destroyed[0].block_id, lever);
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
fn a_bed_half_breaks_with_silent_particles_in_the_update_that_removes_its_partner() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let half = |head: bool| {
        fixture
            .blocks()
            .get_block_id_with_states(
                "minecraft:bed",
                &[("direction", BlockState::Int(0)), ("head_piece_bit", BlockState::Bool(head)), ("occupied_bit", BlockState::Bool(false))],
            )
            .unwrap()
    };
    let (foot, head) = (half(false), half(true));
    assert!(fixture.level_mut().set_block(BlockPos::new(0, 4, 0), 0, foot));
    assert!(fixture.level_mut().set_block(BlockPos::new(0, 4, 1), 0, head));
    fixture.updates().notify(DimensionId(0), IVec3::new(0, 4, 0));
    fixture.step();
    assert_eq!(fixture.at(0, 4, 0), Some(foot), "an intact bed stays");

    fixture.place(IVec3::new(0, 4, 1), "minecraft:air");
    fixture.behave();
    assert_eq!(fixture.at(0, 4, 0), Some(air));
    let effects: Vec<BlockEffectRequest> = fixture.app.world_mut().resource_mut::<Messages<BlockEffectRequest>>().drain().collect();
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect.effect, BlockEffect::DestroyedSilently) && effect.data == foot.raw() && effect.position == glam::Vec3::new(0.0, 4.0, 0.0))
    );
}

#[test]
fn a_lone_bed_half_breaks_only_when_its_partner_cell_changes() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let foot = fixture
        .blocks()
        .get_block_id_with_states(
            "minecraft:bed",
            &[
                ("direction", BlockState::Int(0)),
                ("head_piece_bit", BlockState::Bool(false)),
                ("occupied_bit", BlockState::Bool(false)),
            ],
        )
        .unwrap();
    assert!(fixture.level_mut().set_block(BlockPos::new(0, 4, 0), 0, foot));

    fixture.place(IVec3::new(1, 4, 0), "minecraft:stone");
    fixture.behave();
    assert_eq!(fixture.at(0, 4, 0), Some(foot), "a change beside it leaves the half alone");

    fixture.place(IVec3::new(0, 4, 1), "minecraft:stone");
    fixture.behave();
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
fn identical_ticks_are_all_kept_and_need_a_tick_component() {
    let mut fixture = Fixture::new();
    let position = IVec3::new(1, 10, 1);
    fixture.put(position, "minecraft:sand");
    assert!(fixture.schedule(position, 4));
    assert!(fixture.schedule(position, 9));
    assert!(!fixture.schedule(IVec3::new(2, 10, 1), 4), "air has no tick component");
    assert_eq!(fixture.pending(), 2);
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
fn another_block_type_keeps_its_own_pending_tick() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let position = IVec3::new(1, 10, 1);
    fixture.put(position, "minecraft:sand");
    assert!(fixture.schedule(position, 50));
    fixture.put(position, "minecraft:gravel");
    assert!(fixture.schedule(position, 1));
    assert_eq!(fixture.pending(), 2);
    fixture.step();
    fixture.step();
    assert_eq!(fixture.at(1, 10, 1), Some(air));
}

#[test]
fn scheduled_blocks_outside_the_tick_area_wait_for_it() {
    let mut fixture = Fixture::new();
    let air = fixture.id("minecraft:air");
    let position = IVec3::new(1, 10, 1);
    fixture.level_mut().set_tick_area(&[((5, 5), tick_offsets(1))]);
    fixture.put(position, "minecraft:sand");
    fixture.schedule(position, 1);
    for _ in 0..5 {
        fixture.step();
    }
    assert_eq!(fixture.pending(), 1);
    assert_ne!(fixture.at(1, 10, 1), Some(air));

    fixture.level_mut().set_tick_area(&[((0, 0), tick_offsets(1))]);
    fixture.step();
    assert_eq!(fixture.at(1, 10, 1), Some(air));
    assert_eq!(fixture.pending(), 1, "the landed sand re-checks its support in the same change");
}

#[test]
fn neighbor_chains_stop_at_the_depth_limit() {
    let mut fixture = Fixture::new();
    fixture.app.world_mut().resource_mut::<BlockRegistry>().register(&TOWER_BLOCK);
    fixture.app.add_plugins(ScheduledTickPlugin::<Tower>::new(tower));
    let glass = fixture.id("test:tower");
    let air = fixture.id("minecraft:air");
    let origin = IVec3::new(0, 4, 0);
    fixture.place(origin, "test:tower");

    fixture.step();

    let top = origin.y + MAX_NEIGHBOR_DEPTH as i32 + 2;
    assert_eq!(fixture.at(0, top, 0), Some(glass), "the self and above entries of the last allowed depth still place");
    assert_eq!(fixture.at(0, top + 1, 0), Some(air), "deeper updates are dropped");
}

#[derive(Clone, Copy, Debug)]
struct Relay;

impl BlockComponent for Relay {}

static RELAY_BLOCK: BlockDefinition = crate::block::const_block! {
    identifier: "test:relay",
    states: [],
    components: [Relay, UpdateComponent::Instant],
    permutations: [],
};

#[derive(bevy_ecs::message::Message, Clone, Copy, Debug, PartialEq, Eq)]
struct Relayed(IVec3);

fn relay(tick: &mut TickCtx, _: &Relay) {
    let (pos, air) = (tick.pos(), tick.air());
    tick.write(Relayed(pos));
    tick.set(pos, 0, air);
}

#[test]
fn neighbor_updates_run_depth_first_in_vanilla_order() {
    let mut fixture = Fixture::new();
    fixture.app.world_mut().resource_mut::<BlockRegistry>().register(&RELAY_BLOCK);
    fixture.app.add_message::<Relayed>().add_plugins(ScheduledTickPlugin::<Relay>::new(relay));
    let origin = IVec3::new(0, 10, 0);
    for offset in [IVec3::NEG_X, IVec3::NEG_X * 2, IVec3::X, IVec3::X * 2, IVec3::Y] {
        fixture.put(origin + offset, "test:relay");
    }
    fixture.updates().notify(DimensionId(0), origin);
    fixture.process();
    let order: Vec<IVec3> = fixture.app.world_mut().resource_mut::<Messages<Relayed>>().drain().map(|Relayed(pos)| pos - origin).collect();
    assert_eq!(order, [IVec3::NEG_X, IVec3::NEG_X * 2, IVec3::X, IVec3::X * 2, IVec3::Y]);
}

#[derive(Clone, Copy, Debug)]
struct Mover;

impl BlockComponent for Mover {}

static MOVER_BLOCK: BlockDefinition = crate::block::const_block! {
    identifier: "test:mover",
    states: [],
    components: [Mover],
    permutations: [],
};

#[derive(Clone, Copy, Debug)]
struct Watcher;

impl BlockComponent for Watcher {}

static WATCHER_BLOCK: BlockDefinition = crate::block::const_block! {
    identifier: "test:watcher",
    states: [],
    components: [Watcher, UpdateComponent::Instant],
    permutations: [],
};

#[derive(bevy_ecs::message::Message, Clone, Copy, Debug, PartialEq, Eq)]
struct Seen(BlockId);

fn mover(tick: &mut TickCtx, _: &Mover) {
    let (pos, block, air) = (tick.pos(), tick.id(), tick.air());
    tick.set(pos, 0, air);
    tick.set(pos + IVec3::X * 2, 0, block);
}

fn watch(tick: &mut TickCtx, _: &Watcher) {
    let seen = tick.at(tick.pos() + IVec3::X * 3, 0).expect("loaded");
    tick.write(Seen(seen));
}

#[test]
fn the_neighbours_of_a_write_react_before_the_next_write_of_the_same_tick() {
    let mut fixture = Fixture::new();
    {
        let mut blocks = fixture.app.world_mut().resource_mut::<BlockRegistry>();
        blocks.register(&MOVER_BLOCK);
        blocks.register(&WATCHER_BLOCK);
    }
    fixture
        .app
        .add_message::<Seen>()
        .add_plugins((ScheduledTickPlugin::<Mover>::new(mover), ScheduledTickPlugin::<Watcher>::new(watch)));
    let origin = IVec3::new(4, 10, 4);
    fixture.put(origin, "test:mover");
    fixture.put(origin + IVec3::NEG_X, "test:watcher");
    assert!(fixture.schedule(origin, 1));
    fixture.step();
    let air = fixture.id("minecraft:air");
    let mover = fixture.id("test:mover");
    assert_eq!(fixture.at(6, 10, 4), Some(mover));
    let seen: Vec<Seen> = fixture.app.world_mut().resource_mut::<Messages<Seen>>().drain().collect();
    assert_eq!(seen, [Seen(air)], "the watcher reacts to the emptied cell before the mover lands two cells away");
}

#[test]
fn neighbor_update_budget_leaves_the_rest_queued() {
    let mut fixture = Fixture::new();
    for index in 0..(MAX_NEIGHBOR_UPDATES_PER_TICK / 7 + 5) {
        fixture.updates().notify(DimensionId(0), IVec3::new(0, 20 + index as i32, 0));
    }
    let queued = fixture.updates().len();
    fixture.step();
    assert_eq!(fixture.updates().len(), queued - MAX_NEIGHBOR_UPDATES_PER_TICK);
}

fn flat_generator(blocks: &BlockRegistry, dimension_type: DimensionType) -> FlatGenerator {
    FlatGenerator {
        layers: vec![FlatLayer {
            block_id: blocks.get_block_id("minecraft:stone").unwrap().raw(),
            height: 4,
        }],
        biome: 1,
        air_id: blocks.air().raw(),
        min_sub_chunk_y: dimension_type.min_sub_chunk_y(),
        sub_chunk_count: dimension_type.sub_chunk_count(),
    }
}

fn storage_world(path: &std::path::Path, world_ticks: i64) -> (App, Entity) {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let (level, state) = Level::open(path, "test", 0, &blocks, 4);
    let generator = flat_generator(&blocks, DimensionType::Overworld);
    let mut app = ticking_app(blocks);
    let world = app.world_mut();
    let level = world.spawn((level, WorldState { world_ticks, ..state })).id();
    world.insert_resource(DefaultLevel(level));
    let dimension = world.spawn((Dimension::new(DimensionType::Overworld, generator), InLevel(level))).id();
    for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
        world.get_mut::<Dimension>(dimension).expect("the dimension").request_chunk(x, z);
    }
    while world.get::<Dimension>(dimension).expect("the dimension").loaded_chunks().count() < 9 {
        levels::default_storage_mut(world)
            .expect("the storage")
            .drive_requests(std::time::Instant::now() + std::time::Duration::from_millis(1));
        world.get_mut::<Dimension>(dimension).expect("the dimension").tick();
    }
    (app, dimension)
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
        fixture.level_mut().set_tick_area(&[(area, tick_offsets(1))]);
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
    fixture.level_mut().set_tick_area(&[((0, 0), tick_offsets(1))]);
    let mut ticking = Vec::new();
    fixture.level().tickable_chunks(&mut ticking);
    assert_eq!(ticking, vec![(0, 0)]);
}

#[test]
fn chunk_events_and_candidate_unloading_follow_the_loaded_set() {
    let mut fixture = Fixture::new();
    let mut dimension = fixture.level_mut();
    let events = dimension.chunk_events_since(0).unwrap().to_vec();
    assert!(events.contains(&ChunkEvent::Loaded(0, 0)));
    let cursor = dimension.chunk_event_cursor();
    let mut candidates = HashSet::from([(0, 0), (500, 500)]);
    let report = dimension.unload_candidates(&mut candidates, |_, _| false, 8, &mut Default::default());
    assert_eq!(report.unloaded, 1);
    assert!(candidates.is_empty());
    assert!(dimension.get_chunk(0, 0).is_none());
    assert_eq!(dimension.chunk_events_since(cursor).unwrap(), [ChunkEvent::Unloaded(0, 0)]);
}

#[test]
fn unloading_a_chunk_forgets_its_ticks() {
    let mut fixture = Fixture::new();
    let mut dimension = fixture.level_mut();
    dimension.schedule_tick(IVec3::new(1, 10, 1), 5);
    dimension.schedule_tick(IVec3::new(40, 10, 1), 5);
    assert_eq!(dimension.pending_ticks(), 2);
    let mut candidates = HashSet::from([(0, 0)]);
    dimension.unload_candidates(&mut candidates, |_, _| false, 8, &mut Default::default());
    assert_eq!(fixture.pending(), 1);
    fixture.level_mut().request_chunk(0, 0);
    while fixture.level().get_chunk(0, 0).is_none() {
        fixture.level_mut().tick();
        std::thread::yield_now();
    }
    fixture.level_mut().schedule_tick(IVec3::new(1, 10, 1), 5);
    assert_eq!(fixture.pending(), 2, "a reloaded chunk can be scheduled again");
}

#[test]
fn pending_ticks_survive_a_reload_with_their_remaining_delay() {
    let directory = std::env::temp_dir().join(format!("chorus_pending_ticks_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let position = IVec3::new(4, 9, 5);
    let mut random = 1;

    {
        let (mut app, dimension) = storage_world(&directory, 100);
        let world = app.world_mut();
        let sand = world.resource::<BlockRegistry>().get_block_id("minecraft:sand").unwrap();
        let mut level = world.get_mut::<Dimension>(dimension).expect("the dimension");
        assert!(level.set_block(position.into(), 0, sand));
        level.schedule_block_tick(position, sand, 130, 0);
        for _ in 0..10 {
            run_scheduled_ticks(world, dimension, &mut random);
        }
        assert_eq!(levels::unsaved_chunks(world), 1);
        levels::save_levels_blocking(world);
    }

    let (mut app, dimension) = storage_world(&directory, 5000);
    let world = app.world_mut();
    let (sand, air) = {
        let blocks = world.resource::<BlockRegistry>();
        (blocks.get_block_id("minecraft:sand").unwrap(), blocks.air())
    };
    let block_at = |world: &World| world.get::<Dimension>(dimension).expect("the dimension").get_block(position.into(), 0);
    assert_eq!(world.get::<Dimension>(dimension).expect("the dimension").pending_ticks(), 1);
    for _ in 0..119 {
        run_scheduled_ticks(world, dimension, &mut random);
        assert_eq!(block_at(world), Some(sand));
    }
    run_scheduled_ticks(world, dimension, &mut random);
    assert_eq!(block_at(world), Some(air), "the sand falls after the remaining 120 ticks");
    drop(app);
    let _ = std::fs::remove_dir_all(&directory);
}

fn run_fluids(fixture: &mut Fixture, ticks: usize) {
    for _ in 0..ticks {
        fixture.step();
    }
}

fn liquid_at(fixture: &Fixture, position: IVec3) -> Option<(LiquidType, u8)> {
    let liquid = crate::block::component::liquid_component::liquid_of(fixture.blocks(), fixture.at(position.x, position.y, position.z)?)?;
    Some((liquid.component.liquid_type.clone(), liquid.depth))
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
fn the_water_in_a_waterlogged_block_reacts_to_a_neighbour_change() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    let water = fixture.id("minecraft:water");
    fixture.put(origin, "minecraft:oak_fence");
    assert!(fixture.level_mut().set_block(origin.into(), 1, water));
    run_fluids(&mut fixture, 20);
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), None);

    fixture.updates().notify(DimensionId(0), origin + IVec3::X);
    run_fluids(&mut fixture, 20);
    assert_eq!(liquid_at(&fixture, origin + IVec3::X), Some((vanilla_liquid::WATER, 1)));
}

#[test]
fn a_dimension_that_skips_fluid_ticks_keeps_its_water_where_it_was_placed() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 4, 8);
    fixture.place(origin, "minecraft:water");
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    for _ in 0..80 {
        fixture.step();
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
                level: fixture.level(),
                blocks: fixture.blocks(),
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
    let permutation = fixture.blocks().get_permutation(block).unwrap();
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
            if self.updates().is_empty() {
                return;
            }
            self.process();
        }
        panic!("block updates never settled");
    }

    fn place_id(&mut self, position: IVec3, id: BlockId) {
        assert!(self.level_mut().set_block(position.into(), 0, id));
        self.updates().notify(DimensionId(0), position);
    }

    fn state_of(&self, position: IVec3, name: &str) -> BlockState {
        let id = self.at(position.x, position.y, position.z).expect("loaded");
        self.blocks().get_permutation(id).unwrap().get_state_value(name).cloned().expect(name)
    }

    fn joined(&self, position: IVec3) -> [bool; 4] {
        FENCE_SIDES.map(|side| self.state_of(position, side) == BlockState::Bool(true))
    }

    fn stairs(&self, identifier: &str, facing: i32, upside_down: bool) -> BlockId {
        self.blocks()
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
            .blocks()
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
    assert!(fixture.level_mut().set_block((ORIGIN + IVec3::Z * 6).into(), 0, own));
    assert!(fixture.level_mut().set_block((ORIGIN + IVec3::Z * 7).into(), 0, ahead));
    assert_eq!(fixture.joined(ORIGIN), [false; 4]);

    let changed = fixture.with_level(|level, blocks| level.recompute_shapes(blocks, ORIGIN - IVec3::ONE, ORIGIN + IVec3::new(2, 3, 8)));
    assert_eq!(changed, 5);
    assert_eq!(fixture.joined(ORIGIN), [false, true, false, false]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::X), [false, false, false, true]);
    assert_eq!(fixture.joined(ORIGIN + IVec3::Y * 2), [false, false, true, false]);
    assert_eq!(fixture.corner(ORIGIN + IVec3::Z * 6), "outer_left");
}

fn random_step(fixture: &mut Fixture) {
    fixture.process();
    fixture.random_ticks(1);
}

#[test]
fn placed_magma_feeds_the_water_above_on_the_next_tick() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 5, 8);
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    fixture.put(origin + IVec3::Y, "minecraft:water");
    fixture.place(origin, "minecraft:magma");
    fixture.step();
    let above = fixture
        .at(8, 6, 8)
        .and_then(|block| fixture.blocks().get_permutation(block))
        .map(|permutation| permutation.get_identifier().to_owned());
    assert_eq!(above.as_deref(), Some("minecraft:bubble_column"));
}

fn drag_down(fixture: &Fixture, pos: IVec3) -> Option<bool> {
    let permutation = fixture.at(pos.x, pos.y, pos.z).and_then(|block| fixture.blocks().get_permutation(block))?;
    if permutation.get_identifier() != "minecraft:bubble_column" {
        return None;
    }
    match permutation.get_state_value("drag_down") {
        Some(&BlockState::Bool(drag)) => Some(drag),
        _ => None,
    }
}

#[test]
fn placed_soul_sand_lifts_the_water_above_at_once_and_magma_drags_it_down() {
    let mut fixture = Fixture::new();
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    let (sand, magma) = (IVec3::new(8, 5, 8), IVec3::new(10, 5, 8));
    fixture.put(sand + IVec3::Y, "minecraft:water");
    fixture.put(magma + IVec3::Y, "minecraft:water");
    fixture.place(sand, "minecraft:soul_sand");
    fixture.place(magma, "minecraft:magma");
    fixture.process();
    assert_eq!(drag_down(&fixture, sand + IVec3::Y), Some(false), "soul sand adds its segment when placed");
    assert_eq!(drag_down(&fixture, magma + IVec3::Y), None, "magma waits for its tick");
    fixture.advance();
    assert_eq!(drag_down(&fixture, magma + IVec3::Y), Some(true));
}

#[test]
fn each_column_segment_follows_the_block_below_it() {
    let mut fixture = Fixture::new();
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    let base = IVec3::new(8, 5, 8);
    for height in 1..=3 {
        fixture.put(base + IVec3::Y * height, "minecraft:water");
    }
    fixture.place(base, "minecraft:soul_sand");
    for _ in 0..4 {
        fixture.step();
    }
    assert_eq!((1..=3).map(|height| drag_down(&fixture, base + IVec3::Y * height)).collect::<Vec<_>>(), [Some(false); 3]);
    fixture.place(base, "minecraft:magma");
    for _ in 0..30 {
        fixture.step();
    }
    assert_eq!((1..=3).map(|height| drag_down(&fixture, base + IVec3::Y * height)).collect::<Vec<_>>(), [Some(true); 3]);
    fixture.place(base, "minecraft:stone");
    for _ in 0..30 {
        fixture.step();
    }
    let air = fixture.id("minecraft:air");
    assert_eq!(
        (1..=3).map(|height| fixture.at(8, 5 + height, 8)).collect::<Vec<_>>(),
        [Some(air); 3],
        "unsupported segments leave their water behind"
    );
}

#[test]
fn water_over_soul_sand_queues_a_rising_column_on_the_random_tick_queue() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 5, 8);
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    fixture.put(origin, "minecraft:soul_sand");
    fixture.place(origin + IVec3::Y, "minecraft:water");
    random_step(&mut fixture);
    assert_eq!(drag_down(&fixture, origin + IVec3::Y), None);
    random_step(&mut fixture);
    assert_eq!(drag_down(&fixture, origin + IVec3::Y), Some(false));
}

#[test]
fn water_over_magma_queues_a_bubble_column_on_the_random_tick_queue() {
    let mut fixture = Fixture::new();
    let origin = IVec3::new(8, 5, 8);
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    fixture.put(origin, "minecraft:magma");
    fixture.place(origin + IVec3::Y, "minecraft:water");
    let water = fixture.id("minecraft:water");
    for _ in 0..20 {
        fixture.step();
    }
    assert_eq!(fixture.at(8, 6, 8), Some(water), "the random tick queue does not move without random tick speed");
    random_step(&mut fixture);
    assert_eq!(fixture.at(8, 6, 8), Some(water));
    random_step(&mut fixture);
    assert_eq!(drag_down(&fixture, origin + IVec3::Y), Some(true));
}

#[test]
fn magma_random_ticks_melt_ice_and_snow_above_it() {
    let mut fixture = Fixture::new();
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    fixture.level_mut().set_tick_area(&[((0, 0), tick_offsets(1))]);
    let snow = fixture.id("minecraft:snow_layer");
    let deep_snow = fixture.blocks().with_state(snow, "height", BlockState::Int(3)).expect("snow has a height");
    let ice = fixture.id("minecraft:ice");
    let column = fixture
        .blocks()
        .with_state(fixture.id("minecraft:bubble_column"), "drag_down", BlockState::Bool(true))
        .expect("columns drag");
    for x in 0..16 {
        for z in 0..16 {
            fixture.put(IVec3::new(x, 4, z), "minecraft:magma");
            let cover = if x < 8 { ice } else { deep_snow };
            assert!(fixture.level_mut().set_block(BlockPos::new(x, 5, z), 0, cover));
        }
    }
    for _ in 0..10 {
        fixture.random_ticks(4096);
    }
    let cover = |half: std::ops::Range<i32>| -> Vec<BlockId> { half.flat_map(|x| (0..16).map(move |z| (x, z))).filter_map(|(x, z)| fixture.at(x, 5, z)).collect() };
    let (iced, snowed) = (cover(0..8), cover(8..16));
    assert!(iced.contains(&column), "ice over magma melts into a water source, which then feeds a bubble column");
    assert!(iced.iter().all(|&block| block == ice || block == column));
    assert!(snowed.iter().any(|&block| block != deep_snow), "snow over magma thaws layer by layer");
    assert!(snowed.iter().all(|&block| block == fixture.id("minecraft:air") || fixture.blocks().same_block_type(block, snow)));
}

#[test]
fn magma_melts_ice_into_nothing_in_the_nether() {
    let mut fixture = Fixture::in_nether();
    fixture.level_mut().set_tick_area(&[((0, 0), tick_offsets(1))]);
    let (ice, air) = (fixture.id("minecraft:ice"), fixture.id("minecraft:air"));
    for x in 0..16 {
        for z in 0..16 {
            fixture.put(IVec3::new(x, 4, z), "minecraft:magma");
            assert!(fixture.level_mut().set_block(BlockPos::new(x, 5, z), 0, ice));
        }
    }
    for _ in 0..10 {
        fixture.random_ticks(4096);
    }
    let covers: Vec<BlockId> = (0..16).flat_map(|x| (0..16).map(move |z| (x, z))).filter_map(|(x, z)| fixture.at(x, 5, z)).collect();
    assert!(covers.contains(&air));
    assert!(covers.iter().all(|&block| block == ice || block == air));
    let melted = covers.iter().filter(|&&block| block == air).count();
    let world = fixture.app.world_mut();
    let sounds: Vec<LevelSoundRequest> = world.resource_mut::<Messages<LevelSoundRequest>>().drain().collect();
    let events: Vec<LevelEventRequest> = world.resource_mut::<Messages<LevelEventRequest>>().drain().collect();
    assert_eq!(sounds.iter().filter(|sound| &*sound.name == "fizz" && sound.data == -1).count(), melted);
    assert_eq!(events.iter().filter(|event| event.event_id == 2020 && event.data == ice.raw()).count(), melted);
}

#[test]
fn random_ticks_evolve_a_mixed_grass_field_deterministically() {
    let mut fixture = Fixture::new();
    let dimension = fixture.dimension;
    fixture.app.world_mut().entity_mut(dimension).remove::<FluidFlow>();
    let table = std::sync::Arc::new(crate::level::light::LightTable::from_registry(fixture.blocks()));
    fixture.level_mut().set_light_table(table);
    for x in 0..16 {
        for z in 0..16 {
            let roll = (x * 7 + z * 13 + x * z) % 11;
            fixture.put(IVec3::new(x, 4, z), if roll < 4 { "minecraft:grass_block" } else { "minecraft:dirt" });
            let cover = match (x * 5 + z * 3) % 9 {
                0 => Some("minecraft:stone"),
                1 => Some("minecraft:water"),
                2 => Some("minecraft:short_grass"),
                3 => Some("minecraft:glass"),
                _ => None,
            };
            if let Some(cover) = cover {
                fixture.put(IVec3::new(x, 5, z), cover);
            }
            if x < 6 && z < 10 {
                fixture.put(IVec3::new(x, 8, z), "minecraft:stone");
            }
        }
    }
    fixture.level_mut().update_light(None);
    fixture.rng = RandomTickRng::new(23);
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |value: i64| {
        for byte in value.to_le_bytes() {
            digest = (digest ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    let mut changes = 0;
    for _ in 0..300 {
        for change in fixture.random_ticks(48) {
            changes += 1;
            mix(i64::from(change.pos.x));
            mix(i64::from(change.pos.y));
            mix(i64::from(change.pos.z));
            mix(change.block as i64);
            mix(i64::from(change.notify));
        }
        fixture.level_mut().apply_light_changes();
        fixture.level_mut().update_light(None);
    }
    for x in 0..16 {
        for z in 0..16 {
            mix(i64::from(fixture.at(x, 4, z).expect("loaded").raw()));
        }
    }
    assert_eq!((format!("{digest:016x}"), changes), ("571bdc0756e42109".to_string(), 91));
}

fn wide_fixture(seed: u64) -> Fixture {
    let mut fixture = Fixture::with(|blocks| {
        let mut dimension = flat_dimension(blocks);
        for x in -3..=3 {
            for z in -3..=3 {
                dimension.request_chunk(x, z);
            }
        }
        while dimension.loaded_chunks().count() < 49 {
            dimension.tick();
            std::thread::yield_now();
        }
        dimension
    });
    fixture.rng = RandomTickRng::new(seed);
    fixture
}

fn chunk_orders(fixture: &mut Fixture, ticks: usize) -> Vec<Vec<(i32, i32)>> {
    (0..ticks)
        .map(|_| {
            fixture.advance();
            let mut order = Vec::new();
            fixture.level().tickable_chunks(&mut order);
            order
        })
        .collect()
}

#[test]
fn chunk_order_holds_for_twenty_ticks_and_reshuffles_at_the_boundary() {
    let orders = chunk_orders(&mut wide_fixture(5), 40);
    assert_eq!(orders[0].len(), 25);
    assert!(orders[..20].iter().all(|order| *order == orders[0]));
    assert!(orders[20..].iter().all(|order| *order == orders[20]));
    assert_ne!(orders[0], orders[20]);
    let mut sorted = orders[20].clone();
    sorted.sort_unstable();
    assert_ne!(orders[0], sorted, "chunks do not tick in position order");
}

#[test]
fn the_same_seed_gives_the_same_chunk_order() {
    let orders = chunk_orders(&mut wide_fixture(9), 25);
    assert_eq!(chunk_orders(&mut wide_fixture(9), 25), orders);
    assert_ne!(chunk_orders(&mut wide_fixture(10), 25), orders);
}

#[test]
fn random_ticks_run_before_scheduled_ticks_inside_a_chunk() {
    let mut fixture = Fixture::new();
    grass_field(&mut fixture);
    fixture.level_mut().set_tick_area(&[((0, 0), tick_offsets(1))]);
    let grass = fixture.id("minecraft:grass_block");
    for x in 0..16 {
        let sand = IVec3::new(x, 12, 12);
        fixture.put(sand, "minecraft:sand");
        assert!(fixture.schedule(sand, 1));
        let changes = fixture.random_ticks(4096);
        let spread = changes.iter().position(|change| change.pos.z == 1 && change.block == grass.raw());
        let fell = changes.iter().position(|change| change.pos.x == x && change.pos.z == 12);
        assert!(fell.is_some(), "the scheduled sand falls this tick");
        if let Some(spread) = spread {
            assert!(spread < fell.unwrap());
            return;
        }
    }
    panic!("grass never spread");
}
