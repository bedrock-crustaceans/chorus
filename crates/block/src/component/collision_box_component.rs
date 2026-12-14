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
    pub bounds: Aabb,
    pub entity: Option<CollidingEntity>,
}

#[derive(Clone, Debug)]
pub struct CollisionBoxComponent {
    pub origin: Vec3,
    pub size: Vec3,
    pub enabled: bool,
    pub condition: Option<fn(&CollisionContext) -> bool>,
}

impl BlockComponent for CollisionBoxComponent {}

impl CollisionBoxComponent {
    pub const fn default() -> CollisionBoxComponent {
        Self::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))
    }

    pub const fn new(origin: Vec3, size: Vec3) -> CollisionBoxComponent {
        Self {
            origin,
            size,
            enabled: true,
            condition: None,
        }
    }

    pub const fn disabled(origin: Vec3, size: Vec3) -> CollisionBoxComponent {
        Self {
            origin,
            size,
            enabled: false,
            condition: None,
        }
    }

    pub const fn enabled(enabled: bool) -> CollisionBoxComponent {
        Self { enabled, ..Self::default() }
    }

    pub const fn when(mut self, condition: fn(&CollisionContext) -> bool) -> CollisionBoxComponent {
        self.condition = Some(condition);
        self
    }

    pub fn applies_to(&self, position: IVec3, entity: Option<CollidingEntity>) -> bool {
        let origin = position.as_vec3() + self.origin;
        self.condition.is_none_or(|condition| {
            condition(&CollisionContext {
                position,
                bounds: Aabb::new(origin, origin + self.size),
                entity,
            })
        })
    }
}
