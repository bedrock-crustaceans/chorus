use crate::component::block_component::BlockComponent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Obstacle {
    Passable,
    Partial,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObstacleComponent(pub Obstacle);

impl BlockComponent for ObstacleComponent {}

impl ObstacleComponent {
    pub const PASSABLE: Self = Self(Obstacle::Passable);
    pub const PARTIAL: Self = Self(Obstacle::Partial);
    pub const FULL: Self = Self(Obstacle::Full);
}

impl Default for ObstacleComponent {
    fn default() -> Self {
        Self::FULL
    }
}
