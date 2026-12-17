use crate::block_id;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::liquid_component::{DepthModel, FlowContext, FlowRate, FlowSpeed, Hardening, LiquidComponent};
use chorus_block::component::liquid_detection_component::LiquidTouch;
use chorus_block::component::update_component::{UpdateComponent, UpdateContext};
use glam::IVec3;

pub const VANILLA_DEPTHS: DepthModel = DepthModel {
    state: "liquid_depth",
    max: 15,
    falling: 8,
    max_spread: 7,
};

fn lava_speed(context: &FlowContext) -> FlowSpeed {
    if context.dimension.ultrawarm {
        FlowSpeed { delay: 10, decay: 1 }
    } else {
        FlowSpeed { delay: 30, decay: 2 }
    }
}

pub const GRAVITY: GravityComponent = GravityComponent { delay: 2 };

fn fall_delay(context: &UpdateContext) -> u64 {
    let delay = context.registry.component::<GravityComponent>(context.block).map_or(GRAVITY.delay, |gravity| gravity.delay);
    if context.source == context.position + IVec3::NEG_Y { delay.min(1) } else { delay }
}

fn flow_delay(context: &UpdateContext) -> u64 {
    context
        .registry
        .component::<LiquidComponent>(context.block)
        .map_or(0, |liquid| liquid.speed_in(context.dimension).delay)
}

pub const FALL_UPDATE: UpdateComponent = UpdateComponent::Dynamic(fall_delay);
pub const FLOW_UPDATE: UpdateComponent = UpdateComponent::Dynamic(flow_delay);

pub static WATER_LIQUID: LiquidComponent = LiquidComponent {
    liquid_type: liquid::WATER,
    undetected: LiquidTouch::Blocking,
    still: block_id::WATER,
    flowing: block_id::FLOWING_WATER,
    rate: FlowRate::Fixed(FlowSpeed { delay: 5, decay: 1 }),
    slope_reach: 4,
    infinite_source: true,
    hardening: None,
    depths: VANILLA_DEPTHS,
};

pub static LAVA_LIQUID: LiquidComponent = LiquidComponent {
    liquid_type: liquid::LAVA,
    undetected: LiquidTouch::Blocking,
    still: block_id::LAVA,
    flowing: block_id::FLOWING_LAVA,
    rate: FlowRate::Dynamic(lava_speed),
    slope_reach: 2,
    infinite_source: false,
    hardening: Some(Hardening {
        near: liquid::WATER,
        displaces_into: block_id::STONE,
        source_into: block_id::OBSIDIAN,
        flow_into: block_id::COBBLESTONE,
    }),
    depths: VANILLA_DEPTHS,
};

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
