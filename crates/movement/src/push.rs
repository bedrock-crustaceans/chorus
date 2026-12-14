use crate::collision::{Bounds, Collision, MoveRequest, collide, is_free};
use crate::parameters::CollisionParameters;
use crate::world::{BlockProperties, BodyContext, BodyMotion, CollisionWorld};
use chorus_math::Aabb;
use glam::{IVec3, Vec3};

pub const PISTON_STEP: f32 = 0.5;
pub const CARRY_LAYER: f32 = 0.05;
const DIRECT_MARGIN: f32 = 0.5;
const PRE_MOVE_SHORTFALL: f32 = 0.4;
const DIRECTION_EPSILON: f32 = 1.0e-4;

pub fn axis_inside(pusher: &Aabb, other: &Aabb, direction: IVec3) -> Vec3 {
    for axis in 0..3 {
        let sign = direction[axis];
        if sign == 0 {
            continue;
        }
        let mut push = Vec3::ZERO;
        push[axis] = if sign > 0 { pusher.max[axis] - other.min[axis] } else { pusher.min[axis] - other.max[axis] };
        return push;
    }
    Vec3::ZERO
}

pub fn carry_layer(moved: &Aabb) -> Aabb {
    Aabb::new(Vec3::new(moved.min.x, moved.max.y, moved.min.z), Vec3::new(moved.max.x, moved.max.y + CARRY_LAYER, moved.max.z))
}

pub fn is_carried(layer: &Aabb, feet: Vec3) -> bool {
    feet.y >= layer.min.y && feet.x >= layer.min.x && feet.x <= layer.max.x && feet.z >= layer.min.z && feet.z <= layer.max.z
}

pub fn launch_velocity(push: Vec3) -> Vec3 {
    let length = push.length();
    if length >= DIRECTION_EPSILON { push / length } else { Vec3::ZERO }
}

pub struct PushRequest {
    pub position: Vec3,
    pub bounds: Bounds,
    pub push: Vec3,
    pub on_ground: bool,
    pub step_height: f32,
}

pub fn push_move(world: &dyn CollisionWorld, parameters: &CollisionParameters, request: PushRequest) -> Collision {
    let move_by = |position: Vec3, delta: Vec3| {
        collide(
            world,
            parameters,
            MoveRequest {
                position,
                bounds: request.bounds,
                delta,
                on_ground: request.on_ground,
                flying: false,
                sneak_edge: false,
                motion: BodyMotion::default(),
                step_height: request.step_height,
                depenetration: Vec3::ZERO,
                acceptance: None,
            },
        )
    };
    let length = request.push.length();
    let reach = request.bounds.half_width + DIRECT_MARGIN;
    if length * length < reach * reach {
        return move_by(request.position, request.push);
    }
    let direction = if length >= DIRECTION_EPSILON { request.push / length } else { Vec3::ZERO };
    let ahead = direction * (length - PRE_MOVE_SHORTFALL);
    if !is_free(world, &request.bounds.at_feet(request.position + ahead)) {
        return move_by(request.position, request.push);
    }
    move_by(request.position + ahead, request.push - ahead)
}

pub struct Ignoring<'a> {
    pub world: &'a dyn CollisionWorld,
    pub cells: &'a [IVec3],
}

impl CollisionWorld for Ignoring<'_> {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        if self.cells.contains(&block) { None } else { self.world.collision_box(block) }
    }

    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if !self.cells.contains(&block) {
            self.world.collision_boxes(block, visit);
        }
    }

    fn body_collision_boxes(&self, block: IVec3, body: &BodyContext, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if !self.cells.contains(&block) {
            self.world.body_collision_boxes(block, body, visit);
        }
    }

    fn properties(&self, block: IVec3) -> BlockProperties {
        self.world.properties(block)
    }

    fn is_loaded(&self, block: IVec3) -> bool {
        self.world.is_loaded(block)
    }

    fn min_height(&self) -> Option<f32> {
        self.world.min_height()
    }

    fn entity_boxes(&self, area: &Aabb, visit: &mut dyn FnMut(Vec3, Vec3)) {
        self.world.entity_boxes(area, visit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Empty;

    impl CollisionWorld for Empty {
        fn collision_box(&self, _block: IVec3) -> Option<(Vec3, Vec3)> {
            None
        }

        fn properties(&self, _block: IVec3) -> BlockProperties {
            BlockProperties::AIR
        }
    }

    const PLAYER: Bounds = Bounds { half_width: 0.3, height: 1.8 };

    #[test]
    fn the_push_is_the_overlap_along_the_moving_axis() {
        let arm = Aabb::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.5, 1.0, 1.0));
        let player = PLAYER.at_feet(Vec3::new(1.5, 0.0, 0.5));
        let push = axis_inside(&arm, &player, IVec3::X);
        assert!((push.x - 0.3).abs() < 1e-6 && push.y == 0.0 && push.z == 0.0);
        let down = axis_inside(&arm, &player, IVec3::NEG_Y);
        assert_eq!(down, Vec3::new(0.0, -1.8, 0.0));
    }

    #[test]
    fn a_small_push_is_a_collision_move() {
        let moved = push_move(
            &Empty,
            &crate::profile::vanilla::parameters().collision,
            PushRequest {
                position: Vec3::new(1.5, 0.0, 0.5),
                bounds: PLAYER,
                push: Vec3::new(0.3, 0.0, 0.0),
                on_ground: true,
                step_height: 0.5625,
            },
        );
        assert!((moved.position.x - 1.8).abs() < 1e-6);
    }

    #[test]
    fn a_long_push_moves_ahead_first() {
        let moved = push_move(
            &Empty,
            &crate::profile::vanilla::parameters().collision,
            PushRequest {
                position: Vec3::ZERO,
                bounds: PLAYER,
                push: Vec3::new(1.0, 0.0, 0.0),
                on_ground: false,
                step_height: 0.5625,
            },
        );
        assert!((moved.position.x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn only_entities_on_top_are_carried() {
        let block = Aabb::new(Vec3::ZERO, Vec3::ONE);
        let layer = carry_layer(&block);
        assert!(is_carried(&layer, Vec3::new(0.5, 1.0, 0.5)));
        assert!(!is_carried(&layer, Vec3::new(0.5, 0.99, 0.5)));
        assert!(!is_carried(&layer, Vec3::new(1.2, 1.0, 0.5)));
    }

    #[test]
    fn a_slime_launch_is_the_unit_push() {
        assert_eq!(launch_velocity(Vec3::new(0.0, 0.3, 0.0)), Vec3::Y);
    }
}
