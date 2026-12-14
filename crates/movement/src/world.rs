use chorus_math::Aabb;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fluid {
    Water,
    Lava,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Liquid {
    pub fluid: Fluid,
    pub depth: u8,
}

impl Liquid {
    pub const FALLING_DEPTH: u8 = 8;

    pub fn source(fluid: Fluid) -> Self {
        Self { fluid, depth: 0 }
    }

    pub fn is_falling(&self) -> bool {
        self.depth >= Self::FALLING_DEPTH
    }

    pub fn flow_depth(&self) -> i32 {
        if self.is_falling() { 0 } else { self.depth as i32 }
    }

    pub fn height_fraction(&self) -> f32 {
        let levels = if self.depth > 7 { 1.0 } else { self.depth as f32 + 1.0 };
        levels / 9.0
    }

    pub fn surface(&self, block_y: i32) -> f32 {
        (block_y + 1) as f32 - (self.height_fraction() - 1.0 / 9.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockProperties {
    pub friction: f32,
    pub climbable: bool,
    pub hoverable: bool,
    pub ascendable: bool,
    pub powder_snow: bool,
    pub liquid: Option<Liquid>,
    pub solid: bool,
    pub blocks_motion: bool,
    pub slowdown: Option<Vec3>,
    pub bounciness: f32,
    pub stand_on_slowdown: bool,
    pub prevents_jumping: bool,
    pub carpet_like: bool,
    pub honey_slide: bool,
    pub ground_speed_friction_scale: f32,
    pub soul_speed_surface: bool,
    pub bubble_column: Option<BubbleColumn>,
    pub is_air: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BubbleColumn {
    pub drag_down: bool,
}

impl BlockProperties {
    pub const AIR: Self = Self {
        friction: 0.6,
        climbable: false,
        hoverable: false,
        ascendable: false,
        powder_snow: false,
        liquid: None,
        solid: false,
        blocks_motion: false,
        slowdown: None,
        bounciness: 0.0,
        stand_on_slowdown: false,
        prevents_jumping: false,
        carpet_like: false,
        honey_slide: false,
        ground_speed_friction_scale: 1.0,
        soul_speed_surface: false,
        bubble_column: None,
        is_air: true,
    };

    pub fn with_friction(friction: f32) -> Self {
        Self {
            friction,
            solid: true,
            blocks_motion: true,
            is_air: false,
            ..Self::AIR
        }
    }

    pub fn fluid(&self) -> Option<Fluid> {
        self.liquid.map(|liquid| liquid.fluid)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyMotion {
    pub fall_distance: f32,
    pub sneaking: bool,
    pub descending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyContext {
    pub aabb: Aabb,
    pub velocity: Vec3,
    pub motion: BodyMotion,
}

pub trait CollisionWorld {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)>;
    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if let Some((min, max)) = self.collision_box(block) {
            visit(min, max);
        }
    }
    fn body_collision_boxes(&self, block: IVec3, _body: &BodyContext, visit: &mut dyn FnMut(Vec3, Vec3)) {
        self.collision_boxes(block, visit);
    }
    fn properties(&self, block: IVec3) -> BlockProperties;
    fn is_loaded(&self, _block: IVec3) -> bool {
        true
    }
    fn min_height(&self) -> Option<f32> {
        None
    }
    fn entity_boxes(&self, _area: &Aabb, _visit: &mut dyn FnMut(Vec3, Vec3)) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_follows_liquid_depth() {
        assert_eq!(Liquid::source(Fluid::Water).surface(61), 62.0);
        assert_eq!(Liquid { fluid: Fluid::Water, depth: 8 }.surface(61), 62.0);
        let three = Liquid { fluid: Fluid::Water, depth: 3 }.surface(61);
        assert!((three - (62.0 - 3.0 / 9.0)).abs() < 1e-5);
    }
}
