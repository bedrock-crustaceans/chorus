use crate::component::block_component::BlockComponent;
use crate::component::support_component::{SupportFace, SupportKind};
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementFace {
    Down,
    Up,
    North,
    South,
    East,
    West,
}

impl PlacementFace {
    pub const fn block_face(self) -> BlockFace {
        match self {
            Self::Down => BlockFace::Down,
            Self::Up => BlockFace::Up,
            Self::North => BlockFace::North,
            Self::South => BlockFace::South,
            Self::East => BlockFace::East,
            Self::West => BlockFace::West,
        }
    }

    pub const fn normal(self) -> IVec3 {
        match self {
            Self::Down => IVec3::NEG_Y,
            Self::Up => IVec3::Y,
            Self::North => IVec3::NEG_Z,
            Self::South => IVec3::Z,
            Self::East => IVec3::X,
            Self::West => IVec3::NEG_X,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlacementRule {
    pub allowed_faces: &'static [PlacementFace],
    pub block_filter: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct PlacementFilterComponent {
    pub conditions: &'static [PlacementRule],
    pub denied: &'static [&'static str],
    pub stacks: bool,
    pub support: Option<SupportFace>,
    pub kind: Option<SupportKind>,
}

impl BlockComponent for PlacementFilterComponent {}

impl PlacementFilterComponent {
    pub const fn new(conditions: &'static [PlacementRule]) -> Self {
        Self {
            conditions,
            denied: &[],
            stacks: false,
            support: None,
            kind: None,
        }
    }

    pub const fn with_denied(conditions: &'static [PlacementRule], denied: &'static [&'static str]) -> Self {
        Self {
            conditions,
            denied,
            stacks: false,
            support: None,
            kind: None,
        }
    }

    pub const fn stacking(mut self) -> Self {
        self.stacks = true;
        self
    }

    pub const fn or_supported(mut self, need: SupportFace) -> Self {
        self.support = Some(need);
        self
    }

    pub const fn supported_as(need: SupportFace, kind: SupportKind) -> Self {
        Self {
            conditions: &[],
            denied: &[],
            stacks: false,
            support: Some(need),
            kind: Some(kind),
        }
    }

    pub fn denies(&self, block: &str) -> bool {
        self.denied.contains(&block)
    }

    pub fn allows(&self, face: PlacementFace, block: &str) -> bool {
        self.conditions.iter().any(|rule| rule.allowed_faces.contains(&face) && rule.block_filter.contains(&block))
    }

    pub fn faces(&self) -> impl Iterator<Item = PlacementFace> + '_ {
        let unconditional = self.conditions.is_empty().then_some(PlacementFace::Up);
        self.conditions.iter().flat_map(|rule| rule.allowed_faces.iter().copied()).chain(unconditional)
    }

    pub fn supported_by(&self, own: &str, face: PlacementFace, support: &str) -> bool {
        if self.denies(support) {
            return false;
        }
        (self.conditions.is_empty() && self.support.is_none()) || (self.stacks && face == PlacementFace::Up && support == own) || self.allows(face, support)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON_DIRT: &[PlacementRule] = &[PlacementRule {
        allowed_faces: &[PlacementFace::Up],
        block_filter: &["minecraft:dirt"],
    }];

    #[test]
    fn a_rule_matches_its_face_and_blocks() {
        let filter = PlacementFilterComponent::new(ON_DIRT);
        assert!(filter.allows(PlacementFace::Up, "minecraft:dirt"));
        assert!(!filter.allows(PlacementFace::Down, "minecraft:dirt"));
        assert!(!filter.allows(PlacementFace::Up, "minecraft:stone"));
    }

    #[test]
    fn a_filter_lists_its_allowed_faces_and_accepts_only_undenied_blocks() {
        let filter = PlacementFilterComponent::with_denied(ON_DIRT, &["minecraft:dirt"]);
        assert_eq!(filter.faces().collect::<Vec<_>>(), vec![PlacementFace::Up]);
        assert!(!filter.supported_by("minecraft:poppy", PlacementFace::Up, "minecraft:dirt"));
        assert!(PlacementFilterComponent::new(ON_DIRT).supported_by("minecraft:poppy", PlacementFace::Up, "minecraft:dirt"));
    }

    #[test]
    fn a_filter_without_conditions_allows_nothing() {
        let filter = PlacementFilterComponent::new(&[]);
        assert!(!filter.allows(PlacementFace::Up, "minecraft:dirt"));
    }

    #[test]
    fn a_filter_with_only_denied_blocks_rests_on_anything_else_below() {
        let filter = PlacementFilterComponent::with_denied(&[], &["minecraft:magma"]);
        assert_eq!(filter.faces().collect::<Vec<_>>(), vec![PlacementFace::Up]);
        assert!(filter.supported_by("minecraft:kelp", PlacementFace::Up, "minecraft:sand"));
        assert!(!filter.supported_by("minecraft:kelp", PlacementFace::Up, "minecraft:magma"));
    }

    #[test]
    fn a_stacking_filter_rests_on_its_own_block() {
        let filter = PlacementFilterComponent::new(ON_DIRT).stacking();
        assert!(filter.supported_by("minecraft:cactus", PlacementFace::Up, "minecraft:cactus"));
        assert!(filter.supported_by("minecraft:cactus", PlacementFace::Up, "minecraft:dirt"));
        assert!(!PlacementFilterComponent::new(ON_DIRT).supported_by("minecraft:cactus", PlacementFace::Up, "minecraft:cactus"));
    }

    #[test]
    fn denied_blocks_are_listed_separately_from_allowed_ones() {
        let filter = PlacementFilterComponent::with_denied(ON_DIRT, &["minecraft:magma"]);
        assert!(filter.denies("minecraft:magma"));
        assert!(!filter.denies("minecraft:dirt"));
        assert!(filter.allows(PlacementFace::Up, "minecraft:dirt"));
        assert!(!PlacementFilterComponent::new(ON_DIRT).denies("minecraft:magma"));
    }
}
