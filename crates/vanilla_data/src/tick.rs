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

pub static LAVA_FLOW: FlowTick = FlowTick::hardened(
    liquid::LAVA,
    block_id::LAVA,
    block_id::FLOWING_LAVA,
    Hardening {
        near: liquid::WATER,
        displaces_into: block_id::STONE,
        source_into: block_id::OBSIDIAN,
        flow_into: block_id::COBBLESTONE,
    },
)
.delay(30)
.decay(2)
.speed(lava_speed)
.slope_reach(2)
.depths(VANILLA_DEPTHS);

pub mod liquid {
    use atomicow::CowArc;
    use chorus_block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidRule, LiquidTouch, LiquidType};

    pub const WATER: LiquidType = LiquidType::WATER;
    pub const LAVA: LiquidType = LiquidType::LAVA;

    pub const CONTAINS_WATER: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::containing(WATER)]),
        unlisted: LiquidTouch::Blocking,
    };
    pub const CONTAINS_AND_BROKEN_BY_WATER: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::containing_and_broken(WATER)]),
        unlisted: LiquidTouch::Blocking,
    };
    pub const CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::containing_and_broken(WATER), LiquidRule::broken(LAVA)]),
        unlisted: LiquidTouch::Blocking,
    };
    pub const BROKEN_BY_WATER: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::broken(WATER)]),
        unlisted: LiquidTouch::Blocking,
    };
    pub const BROKEN_BY_LAVA: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::broken(LAVA)]),
        unlisted: LiquidTouch::Blocking,
    };
    pub const BROKEN_BY_WATER_AND_LAVA: LiquidDetectionComponent = LiquidDetectionComponent {
        rules: CowArc::Static(&[LiquidRule::broken(WATER), LiquidRule::broken(LAVA)]),
        unlisted: LiquidTouch::Blocking,
    };
}
