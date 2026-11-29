use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fluid {
    Water,
    Lava,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockProperties {
    pub friction: f32,
    pub climbable: bool,
    pub fluid: Option<Fluid>,
    pub velocity_scale: Vec3,
    pub bounciness: f32,
}

impl BlockProperties {
    pub fn with_friction(friction: f32) -> Self {
        Self {
            friction,
            climbable: false,
            fluid: None,
            velocity_scale: Vec3::ONE,
            bounciness: 0.0,
        }
    }
}

pub trait CollisionWorld: Send + Sync {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)>;
    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if let Some((min, max)) = self.collision_box(block) {
            visit(min, max);
        }
    }
    fn properties(&self, block: IVec3) -> BlockProperties;
}
