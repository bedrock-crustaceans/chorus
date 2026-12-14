use crate::component::block_component::BlockComponent;
use chorus_core::math::Aabb;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollidingEntity {
    pub bounds: Aabb,
    pub velocity: Vec3,
    pub fall_distance: f32,
    pub sneaking: bool,
    pub descending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionContext {
    pub position: IVec3,
    pub entity: Option<CollidingEntity>,
}

#[derive(Clone, Copy, Debug)]
pub enum CollisionBoxComponent {
    Fixed { origin: Vec3, size: Vec3 },
    Disabled,
    Dynamic(fn(&CollisionContext) -> Option<Aabb>),
}

impl BlockComponent for CollisionBoxComponent {}

impl CollisionBoxComponent {
    pub const fn default() -> CollisionBoxComponent {
        Self::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))
    }

    pub const fn new(origin: Vec3, size: Vec3) -> CollisionBoxComponent {
        Self::Fixed { origin, size }
    }

    pub fn shape(&self, position: IVec3, entity: Option<CollidingEntity>) -> Option<Aabb> {
        match self {
            Self::Fixed { origin, size } => Some(Aabb::new(*origin, *origin + *size)),
            Self::Disabled => None,
            Self::Dynamic(shape) => shape(&CollisionContext { position, entity }),
        }
    }

    pub fn is_dynamic(&self) -> bool {
        matches!(self, Self::Dynamic(_))
    }
}
