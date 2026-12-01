use super::*;
use crate::block_id;
use crate::component::liquid_detection_component::{LiquidDetectionComponent, LiquidRule, LiquidTouch};
use crate::r#impl::DEFINITIONS;
use crate::tick::vanilla::liquid;
use std::collections::HashMap;
use std::sync::OnceLock;

fn registry() -> &'static BlockRegistry {
    static REGISTRY: OnceLock<BlockRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = BlockRegistry::new();
        registry.register_all(DEFINITIONS.iter().copied());
        registry
    })
}

fn id(identifier: &str) -> i32 {
    registry().get_block_id(identifier).expect(identifier)
}

fn water(depth: i32) -> i32 {
    WATER_FLOW.liquid_block(registry(), depth as u8)
}

fn lava(depth: i32) -> i32 {
    LAVA_FLOW.liquid_block(registry(), depth as u8)
}

struct TestWorld {
    blocks: HashMap<IVec3, i32>,
    liquids: HashMap<IVec3, i32>,
    writes: Vec<IVec3>,
    scheduled: Vec<(IVec3, u64)>,
    dimension: DimensionInfo,
    brightness: Option<u8>,
}

impl Default for TestWorld {
    fn default() -> Self {
        Self {
            blocks: HashMap::new(),
            liquids: HashMap::new(),
            writes: Vec::new(),
            scheduled: Vec::new(),
            dimension: OVERWORLD,
            brightness: None,
        }
    }
}

impl TestWorld {
    fn at(&self, pos: IVec3) -> i32 {
        self.blocks.get(&pos).copied().unwrap_or_else(|| id(block_id::AIR))
    }

    fn at_liquid_layer(&self, pos: IVec3) -> i32 {
        self.liquids.get(&pos).copied().unwrap_or_else(|| id(block_id::AIR))
    }

    fn tick(&mut self, pos: IVec3) {
        let block = if registry().component::<TickComponent>(self.at(pos)).is_some() {
            self.at(pos)
        } else {
            self.at_liquid_layer(pos)
        };
        let behavior = registry().component::<TickComponent>(block).expect("a ticking block").behavior.clone();
        let mut random = 1;
        let dimension = self.dimension;
        behavior.tick(&mut TickContext::new(self, &dimension, pos, block, &mut random));
    }
}

impl TickWorld for TestWorld {
    fn registry(&self) -> &BlockRegistry {
        registry()
    }

    fn get_block(&self, pos: IVec3, layer: usize) -> Option<i32> {
        (-64..320).contains(&pos.y).then(|| if layer == 0 { self.at(pos) } else { self.at_liquid_layer(pos) })
    }

    fn set_block(&mut self, pos: IVec3, layer: usize, block: i32) -> bool {
        if self.get_block(pos, layer).is_none() {
            return false;
        }
        if layer == 0 {
            self.blocks.insert(pos, block);
        } else {
            self.liquids.insert(pos, block);
        }
        self.writes.push(pos);
        true
    }

    fn schedule(&mut self, pos: IVec3, delay: u64) -> bool {
        self.scheduled.push((pos, delay));
        true
    }

    fn raw_brightness(&self, _pos: IVec3) -> Option<u8> {
        self.brightness
    }
}

const OVERWORLD: DimensionInfo = DimensionInfo::new(0, -64, 384);
const NETHER: DimensionInfo = DimensionInfo::new(1, 0, 128).ultrawarm(true);
const SOURCE: IVec3 = IVec3::new(5, 0, 5);

#[test]
fn water_and_lava_carry_their_own_flow_and_delay() {
    let water_tick = registry().component::<TickComponent>(id(block_id::WATER)).unwrap();
    let lava_tick = registry().component::<TickComponent>(id(block_id::FLOWING_LAVA)).unwrap();
    assert_eq!((water_tick.delay, liquid_of(registry(), water(0)).unwrap().flow.decay), (5, 1));
    assert_eq!((lava_tick.delay, liquid_of(registry(), lava(0)).unwrap().flow.decay), (30, 2));
    assert!(liquid_of(registry(), id(block_id::SAND)).is_none());
    let found = liquid_of(registry(), water(3)).unwrap();
    assert_eq!((found.depth, found.flow.liquid), (3, liquid::WATER));
    assert_eq!(liquid_of(registry(), lava(0)).unwrap().flow.liquid, liquid::LAVA);
    assert!(liquid_of(registry(), id(block_id::STONE)).is_none());
}

#[test]
fn a_source_over_air_falls_and_schedules_the_new_cell() {
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, water(0));
    world.tick(SOURCE);
    assert_eq!(world.writes, vec![SOURCE + IVec3::NEG_Y]);
    assert_eq!(world.at(SOURCE + IVec3::NEG_Y), water(8));
    assert!(world.scheduled.contains(&(SOURCE + IVec3::NEG_Y, 5)));
}

#[test]
fn flow_into_a_container_fills_its_liquid_layer_and_keeps_the_block() {
    let carpet = id("minecraft:blue_carpet");
    let target = SOURCE + IVec3::X;
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, water(0));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.blocks.insert(target, carpet);
    world.blocks.insert(target + IVec3::NEG_Y, id(block_id::STONE));
    for side in [IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z] {
        world.blocks.insert(SOURCE + side + IVec3::NEG_Y, id(block_id::STONE));
    }
    world.tick(SOURCE);
    assert_eq!(world.at(target), carpet);
    assert_eq!(world.at_liquid_layer(target), water(1));
}

#[test]
fn flow_into_a_non_container_replaces_the_block() {
    let target = SOURCE + IVec3::X;
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, water(0));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.blocks.insert(target, id(block_id::TORCH));
    world.blocks.insert(target + IVec3::NEG_Y, id(block_id::STONE));
    for side in [IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z] {
        world.blocks.insert(SOURCE + side + IVec3::NEG_Y, id(block_id::STONE));
    }
    world.tick(SOURCE);
    assert_eq!(world.at(target), water(1));
    assert_eq!(world.at_liquid_layer(target), id(block_id::AIR));
}

#[test]
fn an_unfed_liquid_layer_drains_without_touching_the_block() {
    let carpet = id("minecraft:blue_carpet");
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, carpet);
    world.liquids.insert(SOURCE, water(1));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE), carpet);
    assert_eq!(world.at_liquid_layer(SOURCE), id(block_id::AIR));
}

#[test]
fn a_source_on_stone_spreads_sideways_to_the_next_depth() {
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, water(0));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE + IVec3::X), water(1));
    assert_eq!(world.at(SOURCE + IVec3::NEG_Z), water(1));
}

#[test]
fn ultrawarm_dimensions_speed_lava_up_and_leave_water_alone() {
    let mut world = TestWorld {
        dimension: NETHER,
        ..TestWorld::default()
    };
    world.blocks.insert(SOURCE, lava(0));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE + IVec3::X), lava(1));
    assert!(world.scheduled.contains(&(SOURCE + IVec3::X, 10)));

    let mut normal = TestWorld::default();
    normal.blocks.insert(SOURCE, lava(0));
    normal.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    normal.tick(SOURCE);
    assert_eq!(normal.at(SOURCE + IVec3::X), lava(2));
    assert!(normal.scheduled.contains(&(SOURCE + IVec3::X, 30)));

    let mut water_world = TestWorld {
        dimension: NETHER,
        ..TestWorld::default()
    };
    water_world.blocks.insert(SOURCE, water(0));
    water_world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    water_world.tick(SOURCE);
    assert!(water_world.scheduled.contains(&(SOURCE + IVec3::X, 5)));
}

#[test]
fn lava_touching_new_water_hardens() {
    let mut world = TestWorld::default();
    let lava_at = SOURCE + IVec3::new(2, -1, 0);
    world.blocks.insert(lava_at, lava(0));
    world.blocks.insert(SOURCE + IVec3::X, water(0));
    world.tick(SOURCE + IVec3::X);
    assert_eq!(world.at(lava_at), id(block_id::OBSIDIAN));
}

#[test]
fn magma_turns_the_water_above_it_into_a_bubble_column() {
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, id(block_id::MAGMA));
    world.blocks.insert(SOURCE + IVec3::Y, water(0));
    world.blocks.insert(SOURCE + IVec3::Y * 2, water(0));
    world.tick(SOURCE);
    assert_eq!(world.at(SOURCE + IVec3::Y), id(block_id::BUBBLE_COLUMN));
    assert_eq!(world.at(SOURCE + IVec3::Y * 2), id(block_id::BUBBLE_COLUMN));
    assert_eq!(world.at_liquid_layer(SOURCE + IVec3::Y), water(0));
    assert_eq!(world.at_liquid_layer(SOURCE + IVec3::Y * 2), water(0));
}

#[test]
fn flow_leaves_a_bubble_column_alone_because_it_holds_water() {
    let target = SOURCE + IVec3::X;
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, water(0));
    world.blocks.insert(SOURCE + IVec3::NEG_Y, id(block_id::STONE));
    world.blocks.insert(target, id(block_id::BUBBLE_COLUMN));
    world.liquids.insert(target, water(0));
    world.blocks.insert(target + IVec3::NEG_Y, id(block_id::STONE));
    for side in [IVec3::NEG_X, IVec3::NEG_Z, IVec3::Z] {
        world.blocks.insert(SOURCE + side + IVec3::NEG_Y, id(block_id::STONE));
    }
    world.tick(SOURCE);
    assert_eq!(world.at(target), id(block_id::BUBBLE_COLUMN));
}

#[test]
fn falling_blocks_drop_to_the_surface() {
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE + IVec3::Y * 10, id(block_id::SAND));
    world.blocks.insert(SOURCE, id(block_id::STONE));
    world.tick(SOURCE + IVec3::Y * 10);
    assert_eq!(world.at(SOURCE + IVec3::Y * 10), id(block_id::AIR));
    assert_eq!(world.at(SOURCE + IVec3::Y), id(block_id::SAND));
}

#[test]
fn grass_dies_under_solid_blocks_and_spreads_to_open_dirt() {
    let grass = id(block_id::GRASS_BLOCK);
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, grass);
    world.blocks.insert(SOURCE + IVec3::Y, id(block_id::STONE));
    let behavior = registry().component::<RandomTickComponent>(grass).unwrap().behavior.clone();
    let mut random = 7;
    behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
    assert_eq!(world.at(SOURCE), id(block_id::DIRT));

    let mut spreading = TestWorld::default();
    spreading.blocks.insert(SOURCE, grass);
    spreading.blocks.insert(SOURCE + IVec3::X, id(block_id::DIRT));
    let spread = (0..2000u64).filter(|&seed| {
        let mut world = TestWorld {
            blocks: spreading.blocks.clone(),
            ..TestWorld::default()
        };
        let mut random = seed;
        behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
        world.at(SOURCE + IVec3::X) == grass
    });
    assert!(spread.count() > 0);
}

#[test]
fn grass_survives_dark_water_and_needs_light_to_spread() {
    let grass = id(block_id::GRASS_BLOCK);
    let behavior = registry().component::<RandomTickComponent>(grass).unwrap().behavior.clone();
    let mut world = TestWorld {
        brightness: Some(3),
        ..TestWorld::default()
    };
    world.blocks.insert(SOURCE, grass);
    world.blocks.insert(SOURCE + IVec3::Y, water(0));
    let mut random = 7;
    behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
    assert_eq!(world.at(SOURCE), grass);

    let spreads = |brightness: u8| {
        (0..2000u64).any(|seed| {
            let mut world = TestWorld {
                brightness: Some(brightness),
                ..TestWorld::default()
            };
            world.blocks.insert(SOURCE, grass);
            world.blocks.insert(SOURCE + IVec3::X, id(block_id::DIRT));
            let mut random = seed;
            behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
            world.at(SOURCE + IVec3::X) == grass
        })
    };
    assert!(!spreads(8));
    assert!(spreads(9));
}

#[test]
fn grass_dies_under_liquid_and_spreads_under_plants() {
    let grass = id(block_id::GRASS_BLOCK);
    let behavior = registry().component::<RandomTickComponent>(grass).unwrap().behavior.clone();
    let mut world = TestWorld::default();
    world.blocks.insert(SOURCE, grass);
    world.blocks.insert(SOURCE + IVec3::Y, water(0));
    let mut random = 7;
    behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
    assert_eq!(world.at(SOURCE), id(block_id::DIRT));

    let mut covered = TestWorld::default();
    covered.blocks.insert(SOURCE, grass);
    covered.blocks.insert(SOURCE + IVec3::X, id(block_id::DIRT));
    covered.blocks.insert(SOURCE + IVec3::X + IVec3::Y, id(block_id::SHORT_GRASS));
    let spread = (0..2000u64).filter(|&seed| {
        let mut world = TestWorld {
            blocks: covered.blocks.clone(),
            ..TestWorld::default()
        };
        let mut random = seed;
        behavior.random_tick(&mut TickContext::new(&mut world, &OVERWORLD, SOURCE, grass, &mut random));
        world.at(SOURCE + IVec3::X) == grass
    });
    assert!(spread.count() > 0);
}

#[test]
fn only_blocks_with_a_random_tick_component_take_random_ticks() {
    assert!(registry().component::<RandomTickComponent>(id(block_id::SAND)).is_none());
    assert!(registry().component::<RandomTickComponent>(id(block_id::WATER)).is_none());
    assert!(registry().component::<TickComponent>(id(block_id::GRASS_BLOCK)).is_none());
    assert!(registry().component::<RandomTickComponent>(id(block_id::GRASS_BLOCK)).is_some());
}

#[test]
fn a_custom_liquid_passes_or_stops_by_the_rule_or_the_unlisted_touch() {
    use crate::component::liquid_detection_component::LiquidType;
    const HONEY: LiquidType = LiquidType("honey");
    let honey = FlowTick::new(HONEY, "honey", "flowing_honey").delay(20).decay(1).slope_reach(2).depths(VANILLA_DEPTHS);
    const LETS_HONEY_THROUGH: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(&[LiquidRule::broken(HONEY)]);
    const BLOCKS_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(&[LiquidRule::broken(liquid::WATER)]);
    const PASSES_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Broken).with_rules(&[LiquidRule::containing(liquid::WATER)]);
    assert!(!flow::blocks_by_detection(Some(&LETS_HONEY_THROUGH), &honey));
    assert!(flow::blocks_by_detection(Some(&BLOCKS_HONEY_BY_DEFAULT), &honey));
    assert!(!flow::blocks_by_detection(Some(&PASSES_HONEY_BY_DEFAULT), &honey));
    assert!(flow::blocks_by_detection(None, &honey));
    assert!(!flow::blocks_by_detection(None, &FlowTick::new(HONEY, "honey", "flowing_honey").undetected_touch(LiquidTouch::Broken)));
}
