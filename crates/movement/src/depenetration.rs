use crate::collision::Shapes;
use crate::parameters::CollisionParameters;
use crate::world::CollisionWorld;
use chorus_math::Aabb;
use glam::Vec3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Depenetration {
    pub allowance: Option<Vec3>,
    pub last_move: bool,
    pub consecutive: bool,
    pub towards_closest_space: bool,
}

impl Depenetration {
    pub fn limit(&self, parameters: &CollisionParameters, floor: f32) -> Vec3 {
        let restricted = self.consecutive || self.towards_closest_space;
        let base = if restricted { 0.0 } else { parameters.depenetration_limit };
        let limit = Vec3::splat(base.max(floor));
        self.allowance.map_or(limit, |allowance| limit.max(allowance))
    }

    pub fn after_move(&mut self, parameters: &CollisionParameters, penetration: f32, towards_closest_space: bool) -> bool {
        self.towards_closest_space = towards_closest_space;
        self.allowance = None;
        if penetration < parameters.depenetrated_threshold {
            self.last_move = false;
            self.consecutive = false;
            return false;
        }
        if self.last_move {
            self.consecutive = true;
        } else {
            self.last_move = true;
        }
        towards_closest_space
    }

    pub fn allow(&mut self, parameters: &CollisionParameters, allowance: Vec3) {
        let allowance = allowance.max(Vec3::new(0.0, parameters.correction_lift, 0.0));
        self.allowance = Some(self.allowance.map_or(allowance, |current| current.max(allowance)));
    }

    pub fn resized(&mut self) {
        self.last_move = false;
    }
}

pub fn move_towards_closest_space(parameters: &CollisionParameters, world: &dyn CollisionWorld, aabb: &Aabb, velocity: Vec3) -> Vec3 {
    let area = Aabb::new(aabb.min - Vec3::new(1.0, 0.0, 1.0), aabb.max + Vec3::new(1.0, 0.0, 1.0));
    let (overlapping, remaining): (Vec<Aabb>, Vec<Aabb>) = Shapes::gather(world, area)
        .shapes
        .into_iter()
        .map(|shape| shape.aabb)
        .filter(|shape| shape.intersects(&area))
        .partition(|shape| shape.intersects(aabb));
    if overlapping.is_empty() {
        return velocity;
    }
    let count = overlapping.len() as f32;
    let centre = overlapping.iter().fold(Vec3::ZERO, |sum, shape| sum + (shape.min + shape.max) * 0.5) / count;
    let half = (aabb.max - aabb.min) * 0.5;
    let probe = Aabb::new(Vec3::new(centre.x - half.x, aabb.min.y, centre.z - half.z), Vec3::new(centre.x + half.x, aabb.max.y, centre.z + half.z));
    let own = (aabb.min + aabb.max) * 0.5;
    let mut direction = Vec3::new(own.x - centre.x, 0.0, own.z - centre.z);
    if direction.x.abs() < f32::EPSILON && direction.z.abs() < f32::EPSILON {
        direction = Vec3::new(1.0, 0.0, 1.0);
    }
    let blocked = |offset: Vec3| {
        let reach = probe.expand_towards(offset);
        remaining.iter().any(|shape| shape.intersects(&reach))
    };
    for axis in [0, 2] {
        let mut unit = Vec3::ZERO;
        unit[axis] = if direction[axis] < 0.0 { -1.0 } else { 1.0 };
        if blocked(unit) {
            direction[axis] = if blocked(-unit) { 0.0 } else { -direction[axis] };
        }
    }
    if direction.x.abs() < f32::EPSILON && direction.z.abs() < f32::EPSILON {
        return velocity;
    }
    let length = direction.length();
    let normal = if length >= parameters.closest_space_min_length { direction / length } else { Vec3::ZERO };
    let mut velocity = velocity;
    for axis in [0, 2] {
        let push = normal[axis] * parameters.closest_space_push;
        let limit = push.abs();
        if velocity[axis].abs() < limit {
            velocity[axis] = (velocity[axis] + push).clamp(-limit, limit);
        }
    }
    velocity
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::vanilla;
    use crate::world::BlockProperties;
    use glam::IVec3;

    struct Blocks(Vec<IVec3>);

    impl CollisionWorld for Blocks {
        fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
            self.0.contains(&block).then(|| (block.as_vec3(), block.as_vec3() + Vec3::ONE))
        }

        fn properties(&self, _block: IVec3) -> BlockProperties {
            BlockProperties::AIR
        }
    }

    #[test]
    fn a_mob_may_depenetrate_once_then_is_held_until_it_is_free() {
        let parameters = vanilla::parameters().collision;
        let mut state = Depenetration::default();
        assert_eq!(state.limit(&parameters, 0.0), Vec3::ONE);
        assert!(!state.after_move(&parameters, 0.2, false));
        assert_eq!(state.limit(&parameters, 0.0), Vec3::ONE);
        state.after_move(&parameters, 0.2, false);
        assert_eq!(state.limit(&parameters, 0.0), Vec3::ZERO);
        state.after_move(&parameters, 0.0, false);
        assert_eq!(state.limit(&parameters, 0.0), Vec3::ONE);
    }

    #[test]
    fn a_player_is_held_to_its_floor_plus_a_correction_allowance() {
        let parameters = vanilla::parameters().collision;
        let mut state = Depenetration::default();
        assert!(state.after_move(&parameters, 0.3, true));
        assert_eq!(state.limit(&parameters, 0.01), Vec3::splat(0.01));
        state.allow(&parameters, Vec3::ZERO);
        assert_eq!(state.limit(&parameters, 0.01), Vec3::new(0.01, 0.05, 0.01));
        state.after_move(&parameters, 0.0, true);
        assert_eq!(state.limit(&parameters, 0.01), Vec3::splat(0.01));
    }

    #[test]
    fn a_move_pushes_out_of_a_shallow_overlap_only_within_the_limit() {
        use crate::collision::{Bounds, MoveRequest, collide};
        use crate::world::BodyMotion;
        let parameters = vanilla::parameters().collision;
        let world = Blocks(vec![IVec3::new(0, 0, 0)]);
        let sunk = |depenetration: Vec3| {
            collide(
                &world,
                &parameters,
                MoveRequest {
                    position: Vec3::new(0.5, 0.95, 0.5),
                    bounds: Bounds { half_width: 0.3, height: 1.8 },
                    delta: Vec3::ZERO,
                    on_ground: false,
                    flying: false,
                    sneak_edge: false,
                    motion: BodyMotion::default(),
                    step_height: 0.0,
                    depenetration,
                    acceptance: None,
                },
            )
        };
        let free = sunk(Vec3::ONE);
        assert!((free.position.y - 1.0).abs() < 1e-5 && free.penetration > 0.04, "{free:?}");
        let held = sunk(Vec3::splat(0.01));
        assert!((held.position.y - 0.95).abs() < 1e-6 && held.penetration > 0.04, "{held:?}");
    }

    #[test]
    fn a_body_stuck_in_a_block_drifts_towards_the_open_side() {
        let parameters = vanilla::parameters().collision;
        let world = Blocks(vec![IVec3::new(0, 0, 0), IVec3::new(0, 1, 0), IVec3::new(-1, 0, 0), IVec3::new(-1, 1, 0)]);
        let aabb = (crate::collision::Bounds { half_width: 0.3, height: 1.8 }).at_feet(Vec3::new(0.6, 0.0, 0.5));
        let velocity = move_towards_closest_space(&parameters, &world, &aabb, Vec3::ZERO);
        assert!((velocity.x - 0.1).abs() < 1e-6 && velocity.y == 0.0 && velocity.z.abs() < 1e-6, "{velocity}");
    }
}
