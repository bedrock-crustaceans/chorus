use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::block_component::BlockComponent;
use crate::component::liquid_detection_component::{LiquidDetectionComponent, LiquidTouch, LiquidType};
use crate::state::block_state::BlockState;
use crate::tick::DimensionInfo;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct LiquidComponent {
    pub liquid_type: LiquidType,
    pub undetected: LiquidTouch,
    pub still: CowArc<'static, str>,
    pub flowing: CowArc<'static, str>,
    pub rate: FlowRate,
    pub slope_reach: i32,
    pub infinite_source: bool,
    pub hardening: Option<Hardening>,
    pub depths: DepthModel,
}

impl BlockComponent for LiquidComponent {}

pub struct FlowContext<'a> {
    pub dimension: &'a DimensionInfo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowSpeed {
    pub delay: u64,
    pub decay: i32,
}

#[derive(Clone, Copy, Debug)]
pub enum FlowRate {
    Fixed(FlowSpeed),
    Dynamic(fn(&FlowContext) -> FlowSpeed),
}

impl FlowRate {
    pub fn speed(&self, context: &FlowContext) -> FlowSpeed {
        match self {
            Self::Fixed(speed) => *speed,
            Self::Dynamic(speed) => speed(context),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hardening {
    pub near: LiquidType,
    pub displaces_into: CowArc<'static, str>,
    pub source_into: CowArc<'static, str>,
    pub flow_into: CowArc<'static, str>,
}

#[derive(Clone, Debug)]
pub struct DepthModel {
    pub state: CowArc<'static, str>,
    pub max: u8,
    pub falling: i32,
    pub max_spread: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Liquid<'a> {
    pub depth: u8,
    pub component: &'a LiquidComponent,
}

impl LiquidComponent {
    pub fn speed_in(&self, dimension: &DimensionInfo) -> FlowSpeed {
        self.rate.speed(&FlowContext { dimension })
    }

    pub fn liquid_block(&self, registry: &BlockRegistry, depth: u8) -> Option<BlockId> {
        let depth = depth.min(self.depths.max);
        if depth == 0 {
            registry.get_block_id(&self.still)
        } else {
            registry.get_block_id_with_states(&self.flowing, &[(&self.depths.state, BlockState::Int(depth as i32))])
        }
    }

    pub fn is_blocked_by(&self, detection: Option<&LiquidDetectionComponent>) -> bool {
        detection.map_or(self.undetected, |component| component.touches(&self.liquid_type)) == LiquidTouch::Blocking
    }
}

pub fn liquid_of(registry: &BlockRegistry, block: BlockId) -> Option<Liquid<'_>> {
    let component = registry.component::<LiquidComponent>(block)?;
    let depth = match registry.get_permutation(block)?.get_state_value(&component.depths.state) {
        Some(BlockState::Int(depth)) => (*depth).clamp(0, component.depths.max as i32) as u8,
        _ => 0,
    };
    Some(Liquid { depth, component })
}

pub fn can_hold_liquid(registry: &BlockRegistry, block: BlockId, liquid: BlockId) -> bool {
    liquid_of(registry, liquid).is_some_and(|liquid| {
        registry
            .component::<LiquidDetectionComponent>(block)
            .is_some_and(|detection| detection.can_contain(&liquid.component.liquid_type))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::liquid_detection_component::LiquidRule;
    use atomicow::CowArc;

    #[test]
    fn a_custom_liquid_passes_or_stops_by_the_rule_or_the_unlisted_touch() {
        const HONEY: LiquidType = LiquidType::new("honey");
        let honey = |undetected| LiquidComponent {
            liquid_type: HONEY,
            undetected,
            still: CowArc::Static("honey"),
            flowing: CowArc::Static("flowing_honey"),
            rate: FlowRate::Fixed(FlowSpeed { delay: 20, decay: 1 }),
            slope_reach: 2,
            infinite_source: false,
            hardening: None,
            depths: DepthModel {
                state: CowArc::Static("liquid_depth"),
                max: 15,
                falling: 8,
                max_spread: 7,
            },
        };
        const LETS_HONEY_THROUGH: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(HONEY)]),
            unlisted: LiquidTouch::Blocking,
        };
        const BLOCKS_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(LiquidType::WATER)]),
            unlisted: LiquidTouch::Blocking,
        };
        const PASSES_HONEY_BY_DEFAULT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::containing(LiquidType::WATER)]),
            unlisted: LiquidTouch::Broken,
        };
        let blocking = honey(LiquidTouch::Blocking);
        assert!(!blocking.is_blocked_by(Some(&LETS_HONEY_THROUGH)));
        assert!(blocking.is_blocked_by(Some(&BLOCKS_HONEY_BY_DEFAULT)));
        assert!(!blocking.is_blocked_by(Some(&PASSES_HONEY_BY_DEFAULT)));
        assert!(blocking.is_blocked_by(None));
        assert!(!honey(LiquidTouch::Broken).is_blocked_by(None));
    }
}
