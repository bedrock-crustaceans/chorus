use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LiquidType(pub &'static str);

impl LiquidType {
    pub const WATER: Self = Self("water");
    pub const LAVA: Self = Self("lava");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiquidTouch {
    Blocking,
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug)]
pub struct LiquidDetectionComponent {
    pub rules: &'static [LiquidRule],
    pub unlisted: LiquidTouch,
}

impl BlockComponent for LiquidDetectionComponent {}

impl LiquidDetectionComponent {
    pub const fn new(unlisted: LiquidTouch) -> Self {
        Self { rules: &[], unlisted }
    }

    pub const fn with_rules(mut self, rules: &'static [LiquidRule]) -> Self {
        self.rules = rules;
        self
    }

    pub fn rule(&self, liquid_type: LiquidType) -> Option<&LiquidRule> {
        self.rules.iter().find(|rule| rule.liquid_type == liquid_type)
    }

    pub fn can_contain(&self, liquid_type: LiquidType) -> bool {
        self.rule(liquid_type).is_some_and(|rule| rule.can_contain_liquid)
    }

    pub fn touches(&self, liquid_type: LiquidType) -> LiquidTouch {
        self.rule(liquid_type).map_or(self.unlisted, |rule| rule.on_liquid_touches)
    }

    pub fn broken_by_any(&self) -> bool {
        self.unlisted == LiquidTouch::Broken || self.rules.iter().any(|rule| rule.on_liquid_touches == LiquidTouch::Broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HONEY: LiquidType = LiquidType("honey");
    const SLIME: LiquidType = LiquidType("slime");

    #[test]
    fn an_unlisted_liquid_takes_the_unlisted_touch() {
        const BLOCKING: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(&[LiquidRule::broken(HONEY)]);
        const BREAKING: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Broken).with_rules(&[LiquidRule::containing(HONEY)]);
        assert_eq!(BLOCKING.touches(SLIME), LiquidTouch::Blocking);
        assert_eq!(BREAKING.touches(SLIME), LiquidTouch::Broken);
    }

    #[test]
    fn a_listed_liquid_ignores_the_unlisted_touch() {
        const COMPONENT: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(&[LiquidRule::broken(HONEY)]);
        assert_eq!(COMPONENT.touches(HONEY), LiquidTouch::Broken);
    }

    #[test]
    fn only_containing_rules_can_contain_a_liquid() {
        const COMPONENT: LiquidDetectionComponent = LiquidDetectionComponent::new(LiquidTouch::Blocking).with_rules(&[LiquidRule::containing_and_broken(HONEY), LiquidRule::broken(SLIME)]);
        assert!(COMPONENT.can_contain(HONEY));
        assert!(!COMPONENT.can_contain(SLIME));
        assert!(!LiquidDetectionComponent::new(LiquidTouch::Blocking).can_contain(HONEY));
    }
}
