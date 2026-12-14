use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiquidType(pub CowArc<'static, str>);

impl LiquidType {
    pub const WATER: Self = Self::new("water");
    pub const LAVA: Self = Self::new("lava");

    pub const fn new(id: &'static str) -> Self {
        Self(CowArc::Static(id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiquidTouch {
    Blocking,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiquidRule {
    pub liquid_type: LiquidType,
    pub can_contain_liquid: bool,
    pub on_liquid_touches: LiquidTouch,
}

impl LiquidRule {
    pub const fn new(liquid_type: LiquidType, can_contain_liquid: bool, on_liquid_touches: LiquidTouch) -> Self {
        Self {
            liquid_type,
            can_contain_liquid,
            on_liquid_touches,
        }
    }

    pub const fn containing(liquid_type: LiquidType) -> Self {
        Self::new(liquid_type, true, LiquidTouch::Blocking)
    }

    pub const fn containing_and_broken(liquid_type: LiquidType) -> Self {
        Self::new(liquid_type, true, LiquidTouch::Broken)
    }

    pub const fn broken(liquid_type: LiquidType) -> Self {
        Self::new(liquid_type, false, LiquidTouch::Broken)
    }
}

#[derive(Clone, Debug)]
pub struct LiquidDetectionComponent {
    pub rules: CowArc<'static, [LiquidRule]>,
    pub unlisted: LiquidTouch,
}

impl BlockComponent for LiquidDetectionComponent {}

impl LiquidDetectionComponent {
    pub const fn new(unlisted: LiquidTouch) -> Self {
        Self { rules: CowArc::Static(&[]), unlisted }
    }

    pub fn rule(&self, liquid_type: &LiquidType) -> Option<&LiquidRule> {
        self.rules.iter().find(|rule| rule.liquid_type == *liquid_type)
    }

    pub fn can_contain(&self, liquid_type: &LiquidType) -> bool {
        self.rule(liquid_type).is_some_and(|rule| rule.can_contain_liquid)
    }

    pub fn touches(&self, liquid_type: &LiquidType) -> LiquidTouch {
        self.rule(liquid_type).map_or(self.unlisted, |rule| rule.on_liquid_touches)
    }

    pub fn broken_by_any(&self) -> bool {
        self.unlisted == LiquidTouch::Broken || self.rules.iter().any(|rule| rule.on_liquid_touches == LiquidTouch::Broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HONEY: LiquidType = LiquidType::new("honey");
    const SLIME: LiquidType = LiquidType::new("slime");

    #[test]
    fn an_unlisted_liquid_takes_the_unlisted_touch() {
        const BLOCKING: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(HONEY)]),
            unlisted: LiquidTouch::Blocking,
        };
        const BREAKING: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::containing(HONEY)]),
            unlisted: LiquidTouch::Broken,
        };
        assert_eq!(BLOCKING.touches(&SLIME), LiquidTouch::Blocking);
        assert_eq!(BREAKING.touches(&SLIME), LiquidTouch::Broken);
    }

    #[test]
    fn a_listed_liquid_ignores_the_unlisted_touch() {
        const COMPONENT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::broken(HONEY)]),
            unlisted: LiquidTouch::Blocking,
        };
        assert_eq!(COMPONENT.touches(&HONEY), LiquidTouch::Broken);
    }

    #[test]
    fn only_containing_rules_can_contain_a_liquid() {
        const COMPONENT: LiquidDetectionComponent = LiquidDetectionComponent {
            rules: CowArc::Static(&[LiquidRule::containing_and_broken(HONEY), LiquidRule::broken(SLIME)]),
            unlisted: LiquidTouch::Blocking,
        };
        assert!(COMPONENT.can_contain(&HONEY));
        assert!(!COMPONENT.can_contain(&SLIME));
        assert!(!LiquidDetectionComponent::new(LiquidTouch::Blocking).can_contain(&HONEY));
    }
}
