use crate::component::block_component::BlockComponent;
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
    pub rechecked: bool,
}

impl BlockComponent for PlacementFilterComponent {}

impl PlacementFilterComponent {
    pub const fn new(conditions: &'static [PlacementRule]) -> Self {
        Self {
            conditions,
            denied: &[],
            rechecked: false,
        }
    }

    pub const fn with_denied(conditions: &'static [PlacementRule], denied: &'static [&'static str]) -> Self {
        Self { conditions, denied, rechecked: false }
    }

    pub const fn rechecked(mut self) -> Self {
        self.rechecked = true;
        self
    }

    pub fn denies(&self, block: &str) -> bool {
        self.denied.contains(&block)
    }

    pub fn allows(&self, face: PlacementFace, block: &str) -> bool {
        self.conditions.iter().any(|rule| rule.allowed_faces.contains(&face) && rule.block_filter.contains(&block))
    }

    pub fn supported<'a>(&self, support: impl Fn(PlacementFace) -> Option<&'a str>) -> bool {
        self.conditions
            .iter()
            .flat_map(|rule| rule.allowed_faces)
            .any(|&face| support(face).is_some_and(|block| self.allows(face, block) && !self.denies(block)))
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
    fn support_is_looked_up_through_the_allowed_faces() {
        let filter = PlacementFilterComponent::new(ON_DIRT);
        assert!(filter.supported(|face| (face == PlacementFace::Up).then_some("minecraft:dirt")));
        assert!(!filter.supported(|_| Some("minecraft:stone")));
        assert!(!filter.supported(|_| None));
    }

    #[test]
    fn a_filter_without_conditions_allows_nothing() {
        let filter = PlacementFilterComponent::new(&[]);
        assert!(!filter.allows(PlacementFace::Up, "minecraft:dirt"));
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
