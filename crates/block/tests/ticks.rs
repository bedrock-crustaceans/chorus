use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::liquid_component::{FlowSpeed, LiquidComponent, liquid_of};
use chorus_block::tick::*;
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::block_id;
use chorus_vanilla_data::tick::{LAVA_LIQUID, WATER_LIQUID, liquid};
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
    registry().get_block_id(identifier).expect(identifier).raw()
}

fn water(depth: u8) -> i32 {
    WATER_LIQUID.liquid_block(registry(), depth).expect("water").raw()
}

fn lava(depth: u8) -> i32 {
    LAVA_LIQUID.liquid_block(registry(), depth).expect("lava").raw()
}

#[test]
fn water_and_lava_carry_their_own_flow_and_delay() {
    let overworld = DimensionInfo::new(0, -64, 384);
    let nether = DimensionInfo::new(1, 0, 128).ultrawarm(true);
    let speed = |block: i32, dimension: &DimensionInfo| liquid_of(registry(), BlockId(block)).unwrap().component.speed_in(dimension);
    assert_eq!(speed(water(0), &overworld), FlowSpeed { delay: 5, decay: 1 });
    assert_eq!(speed(water(0), &nether), FlowSpeed { delay: 5, decay: 1 });
    assert_eq!(speed(id(block_id::FLOWING_LAVA), &overworld), FlowSpeed { delay: 30, decay: 2 });
    assert_eq!(speed(lava(0), &nether), FlowSpeed { delay: 10, decay: 1 });
    assert!(liquid_of(registry(), BlockId(id(block_id::SAND))).is_none());
    let found = liquid_of(registry(), BlockId(water(3))).unwrap();
    assert_eq!((found.depth, found.component.liquid_type.clone()), (3, liquid::WATER));
    assert_eq!(liquid_of(registry(), BlockId(lava(0))).unwrap().component.liquid_type, liquid::LAVA);
    assert!(liquid_of(registry(), BlockId(id(block_id::STONE))).is_none());
}

#[test]
fn only_grass_spreads_onto_dirt() {
    assert!(registry().component::<SpreadsOnto>(BlockId(id(block_id::SAND))).is_none());
    assert!(registry().component::<SpreadsOnto>(BlockId(id(block_id::WATER))).is_none());
    assert!(!registry().has_component::<LiquidComponent>(BlockId(id(block_id::GRASS_BLOCK))) && !registry().has_component::<GravityComponent>(BlockId(id(block_id::GRASS_BLOCK))));
    assert!(
        registry()
            .component::<SpreadsOnto>(BlockId(id(block_id::GRASS_BLOCK)))
            .is_some_and(|spreads| &*spreads.bare == block_id::DIRT)
    );
}
