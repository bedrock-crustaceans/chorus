use crate::block_id;
use atomicow::CowArc;
use chorus_block::BlockId;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::liquid_component::{DepthModel, FlowContext, FlowRate, FlowSpeed, Hardening, LiquidComponent};
use chorus_block::component::liquid_detection_component::LiquidTouch;
use chorus_block::component::update_component::{UpdateComponent, UpdateContext, UpdateReaction};
use chorus_block::support::is_supported;
use chorus_block::tick::QueuedTick;
use glam::IVec3;

pub const VANILLA_DEPTHS: DepthModel = DepthModel {
    state: CowArc::Static("liquid_depth"),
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

fn fall_delay(context: &UpdateContext) -> UpdateReaction {
    let delay = context.registry.component::<GravityComponent>(context.block).map_or(GRAVITY.delay, |gravity| gravity.delay);
    UpdateReaction::Queue(QueuedTick::scheduled(if context.source == context.position + IVec3::NEG_Y { delay.min(1) } else { delay }))
}

fn flow_delay(context: &UpdateContext) -> UpdateReaction {
    let delay = context
        .registry
        .component::<LiquidComponent>(context.block)
        .map_or(0, |liquid| liquid.speed_in(context.dimension).delay);
    let tick = QueuedTick::scheduled(delay);
    if context.source != context.position && context.is_queued(tick) {
        return UpdateReaction::Ignore;
    }
    UpdateReaction::Queue(tick)
}

fn is_water(context: &UpdateContext, block: Option<BlockId>) -> bool {
    block
        .and_then(|block| context.registry.component::<LiquidComponent>(block))
        .is_some_and(|liquid| liquid.liquid_type == liquid::WATER)
}

fn is_named(context: &UpdateContext, block: Option<BlockId>, names: &[&str]) -> bool {
    block
        .and_then(|block| context.registry.get_permutation(block))
        .is_some_and(|permutation| names.contains(&permutation.get_identifier()))
}

fn water_above(context: &UpdateContext) -> bool {
    context.source == context.position + IVec3::Y && is_water(context, context.world.block(context.source, 0))
}

fn magma_reaction(context: &UpdateContext) -> UpdateReaction {
    if context.source == context.position {
        return UpdateReaction::Queue(QueuedTick::scheduled(1));
    }
    if water_above(context) && !context.world.has_pending_tick(context.position) {
        return UpdateReaction::Queue(QueuedTick::random(2));
    }
    let source = context.world.block(context.source, 0);
    let chills = is_named(context, source, &[block_id::ICE, block_id::ICICLE, block_id::SNOW_LAYER]) || is_water(context, source);
    if chills && !context.world.has_pending_tick(context.position) {
        UpdateReaction::Queue(QueuedTick::random(160 + u64::from(context.random_below(160))))
    } else {
        UpdateReaction::Ignore
    }
}

fn soul_sand_reaction(context: &UpdateContext) -> UpdateReaction {
    if context.source == context.position {
        UpdateReaction::Run
    } else if water_above(context) {
        UpdateReaction::Queue(QueuedTick::random(2))
    } else {
        UpdateReaction::Ignore
    }
}

fn coral_delay(context: &UpdateContext, placed: u64) -> UpdateReaction {
    let delay = if !is_supported(context.registry, context.block, context.position, |cell| context.world.block(cell, 0)) {
        1
    } else if context.source == context.position {
        placed
    } else {
        40 + u64::from(context.random_below(160))
    };
    UpdateReaction::Queue(QueuedTick::scheduled(delay))
}

fn coral_reaction(context: &UpdateContext) -> UpdateReaction {
    coral_delay(context, 40 + u64::from(context.random_below(160)))
}

fn coral_fan_reaction(context: &UpdateContext) -> UpdateReaction {
    coral_delay(context, 1)
}

fn coral_block_reaction(context: &UpdateContext) -> UpdateReaction {
    coral_delay(context, 45)
}

pub const CORAL_UPDATE: UpdateComponent = UpdateComponent::Dynamic(coral_reaction);
pub const CORAL_FAN_UPDATE: UpdateComponent = UpdateComponent::Dynamic(coral_fan_reaction);
pub const CORAL_BLOCK_UPDATE: UpdateComponent = UpdateComponent::Dynamic(coral_block_reaction);
pub const FALL_UPDATE: UpdateComponent = UpdateComponent::Dynamic(fall_delay);
pub const FLOW_UPDATE: UpdateComponent = UpdateComponent::Dynamic(flow_delay);
fn column_reaction(context: &UpdateContext) -> UpdateReaction {
    UpdateReaction::Queue(QueuedTick::scheduled(if context.source == context.position { 1 } else { 6 }))
}

pub const COLUMN_UPDATE: UpdateComponent = UpdateComponent::Dynamic(column_reaction);
pub const MAGMA_UPDATE: UpdateComponent = UpdateComponent::Dynamic(magma_reaction);
pub const SOUL_SAND_UPDATE: UpdateComponent = UpdateComponent::Dynamic(soul_sand_reaction);

pub static WATER_LIQUID: LiquidComponent = LiquidComponent {
    liquid_type: liquid::WATER,
    undetected: LiquidTouch::Blocking,
    still: CowArc::Static(block_id::WATER),
    flowing: CowArc::Static(block_id::FLOWING_WATER),
    rate: FlowRate::Fixed(FlowSpeed { delay: 5, decay: 1 }),
    slope_reach: 4,
    infinite_source: true,
    hardening: None,
    depths: VANILLA_DEPTHS,
};

pub static LAVA_LIQUID: LiquidComponent = LiquidComponent {
    liquid_type: liquid::LAVA,
    undetected: LiquidTouch::Blocking,
    still: CowArc::Static(block_id::LAVA),
    flowing: CowArc::Static(block_id::FLOWING_LAVA),
    rate: FlowRate::Dynamic(lava_speed),
    slope_reach: 2,
    infinite_source: false,
    hardening: Some(Hardening {
        near: liquid::WATER,
        displaces_into: CowArc::Static(block_id::STONE),
        source_into: CowArc::Static(block_id::OBSIDIAN),
        flow_into: CowArc::Static(block_id::COBBLESTONE),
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
