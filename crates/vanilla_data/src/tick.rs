use crate::block_id;
use chorus_block::tick::{DepthModel, DimensionInfo, FlowSpeed, FlowTick, Hardening};

pub const VANILLA_DEPTHS: DepthModel = DepthModel {
    state: "liquid_depth",
    max: 15,
    falling: 8,
    max_spread: 7,
};

fn lava_speed(dimension: &DimensionInfo) -> FlowSpeed {
    if dimension.ultrawarm {
        FlowSpeed { delay: 10, decay: 1 }
    } else {
        FlowSpeed { delay: 30, decay: 2 }
    }
}

pub static WATER_FLOW: FlowTick = FlowTick::new(liquid::WATER, block_id::WATER, block_id::FLOWING_WATER)
    .delay(5)
    .decay(1)
    .slope_reach(4)
    .infinite_source()
    .depths(VANILLA_DEPTHS);

pub static LAVA_FLOW: FlowTick = FlowTick::new(liquid::LAVA, block_id::LAVA, block_id::FLOWING_LAVA)
    .delay(30)
    .decay(2)
    .speed(lava_speed)
    .slope_reach(2)
    .depths(VANILLA_DEPTHS)
    .hardens_against(Hardening {
        near: liquid::WATER,
        displaces_into: block_id::STONE,
        source_into: block_id::OBSIDIAN,
        flow_into: block_id::COBBLESTONE,
    });

pub mod liquid {
    use chorus_block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidRule, LiquidTouch, LiquidType};

    pub const WATER: LiquidType = LiquidType::WATER;
    pub const LAVA: LiquidType = LiquidType::LAVA;

    const fn vanilla(rules: &'static [LiquidRule]) -> LiquidDetectionComponent {
        LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(rules)
    }

    pub const CONTAINS_WATER: LiquidDetectionComponent = vanilla(&[LiquidRule::containing(WATER)]);
    pub const CONTAINS_AND_BROKEN_BY_WATER: LiquidDetectionComponent = vanilla(&[LiquidRule::containing_and_broken(WATER)]);
    pub const CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA: LiquidDetectionComponent = vanilla(&[LiquidRule::containing_and_broken(WATER), LiquidRule::broken(LAVA)]);
    pub const BROKEN_BY_WATER: LiquidDetectionComponent = vanilla(&[LiquidRule::broken(WATER)]);
    pub const BROKEN_BY_LAVA: LiquidDetectionComponent = vanilla(&[LiquidRule::broken(LAVA)]);
    pub const BROKEN_BY_WATER_AND_LAVA: LiquidDetectionComponent = vanilla(&[LiquidRule::broken(WATER), LiquidRule::broken(LAVA)]);
}
