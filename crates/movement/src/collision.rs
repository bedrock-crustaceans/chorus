use crate::acceptance::{AcceptanceRequest, accept};
use crate::parameters::CollisionParameters;
use crate::world::{BodyContext, BodyMotion, CollisionWorld};
use chorus_math::Aabb;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub half_width: f32,
    pub height: f32,
}

impl Bounds {
    pub fn at_feet(self, feet: Vec3) -> Aabb {
        Aabb::from_feet(feet, self.half_width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub aabb: Aabb,
    pub block: Option<IVec3>,
}

#[derive(Clone, Debug, Default)]
pub struct Shapes {
    pub shapes: Vec<Shape>,
    pub unloaded: bool,
}

impl Shapes {
    pub fn gather(world: &dyn CollisionWorld, area: Aabb) -> Self {
        Self::gather_with(area, |block, visit| world.collision_boxes(block, visit))
    }

    pub fn gather_for_body(world: &dyn CollisionWorld, area: Aabb, body: &BodyContext) -> Self {
        Self::gather_with(area, |block, visit| world.body_collision_boxes(block, body, visit))
    }

    fn gather_with(area: Aabb, boxes: impl Fn(IVec3, &mut dyn FnMut(Vec3, Vec3))) -> Self {
        let from = (area.min - Vec3::ONE).floor().as_ivec3();
        let to = (area.max + Vec3::ONE).floor().as_ivec3();
        let mut shapes = Vec::new();
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                for x in from.x..=to.x {
                    let block = IVec3::new(x, y, z);
                    boxes(block, &mut |min, max| {
                        shapes.push(Shape {
                            aabb: Aabb::new(min, max),
                            block: Some(block),
                        })
                    });
                }
            }
        }
        Self { shapes, unloaded: false }
    }

    pub fn gather_for_move(world: &dyn CollisionWorld, parameters: &CollisionParameters, fetch: Aabb, body: &BodyContext) -> Self {
        let mut gathered = Self::gather_for_body(world, fetch, body);
        let margin = parameters.unloaded_margin;
        let (low, high) = fetch.block_range();
        let extent = parameters.unloaded_extent;
        for chunk_z in ((low.z - margin) >> 4)..=((high.z + margin) >> 4) {
            for chunk_x in ((low.x - margin) >> 4)..=((high.x + margin) >> 4) {
                if !world.is_loaded(IVec3::new(chunk_x << 4, 0, chunk_z << 4)) {
                    let corner = Vec3::new((chunk_x << 4) as f32, -extent, (chunk_z << 4) as f32);
                    gathered.shapes.push(Shape {
                        aabb: Aabb::new(corner, corner + Vec3::new(16.0, 2.0 * extent, 16.0)),
                        block: None,
                    });
                    gathered.unloaded = true;
                }
            }
        }
        if let Some(min_height) = world.min_height().filter(|min_height| fetch.max.y < *min_height) {
            gathered.shapes.push(Shape {
                aabb: Aabb::new(
                    Vec3::new(fetch.min.x, f32::MIN, fetch.min.z),
                    Vec3::new(fetch.max.x, min_height - parameters.void_floor_drop, fetch.max.z),
                ),
                block: None,
            });
        }
        let grown = Aabb::new(fetch.min - Vec3::splat(parameters.entity_margin), fetch.max + Vec3::splat(parameters.entity_margin));
        world.entity_boxes(&grown, &mut |min, max| {
            gathered.shapes.push(Shape {
                aabb: Aabb::new(min, max),
                block: None,
            })
        });
        gathered
    }

    pub fn blocks_only(&self) -> Self {
        Self {
            shapes: self.shapes.iter().copied().filter(|shape| shape.block.is_some()).collect(),
            unloaded: false,
        }
    }

    pub fn has_non_block(&self) -> bool {
        self.shapes.iter().any(|shape| shape.block.is_none())
    }

    pub fn any_intersects(&self, aabb: &Aabb) -> bool {
        self.shapes.iter().any(|shape| shape.aabb.intersects(aabb))
    }

    pub fn move_with_depenetration(&self, aabb: &Aabb, delta: Vec3, limit: Vec3, epsilon: f32) -> (Vec3, f32) {
        let mut penetration = 0.0;
        let delta = self.shapes.iter().rev().fold(delta, |delta, shape| {
            let clip = clip_collide(&shape.aabb, aabb, delta, epsilon);
            penetration += clip.penetration;
            if clip.penetration <= limit[clip.axis] { clip.pushed } else { clip.plain }
        });
        (delta, penetration)
    }

    pub fn move_yxz(&self, aabb: Aabb, delta: Vec3, limit: Vec3, epsilon: f32) -> Sweep {
        let mut sweep = Sweep {
            aabb,
            moved: Vec3::ZERO,
            penetration: 0.0,
        };
        for axis in [1, 0, 2] {
            let mut step = Vec3::ZERO;
            step[axis] = delta[axis];
            let (step, penetration) = self.move_with_depenetration(&sweep.aabb, step, limit, epsilon);
            sweep.aabb = sweep.aabb.offset(step);
            sweep.moved += step;
            sweep.penetration += penetration;
        }
        sweep
    }

    fn under<'a>(&'a self, aabb: &'a Aabb, epsilon: f32) -> impl Iterator<Item = &'a Shape> {
        self.shapes
            .iter()
            .filter(move |shape| (shape.aabb.max.y - aabb.min.y).abs() <= epsilon)
            .filter(|shape| [0, 2].into_iter().all(|axis| shape.aabb.min[axis] < aabb.max[axis] && aabb.min[axis] < shape.aabb.max[axis]))
    }

    pub fn supports(&self, aabb: &Aabb, epsilon: f32) -> bool {
        self.under(aabb, epsilon).next().is_some()
    }

    pub fn standing_on(&self, aabb: &Aabb, epsilon: f32) -> Option<IVec3> {
        let feet = aabb.feet();
        self.under(aabb, epsilon)
            .filter_map(|shape| shape.block.map(|block| (block, shape)))
            .min_by(|a, b| {
                let distance = |block: IVec3| (block.as_vec3() + Vec3::splat(0.5) - feet).with_y(0.0).length_squared();
                distance(a.0).total_cmp(&distance(b.0))
            })
            .map(|(block, _)| block)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub aabb: Aabb,
    pub moved: Vec3,
    pub penetration: f32,
}

struct Clip {
    penetration: f32,
    axis: usize,
    plain: Vec3,
    pushed: Vec3,
}

fn clip_collide(shape: &Aabb, aabb: &Aabb, delta: Vec3, epsilon: f32) -> Clip {
    let gap = |value: f32| if value.abs() <= epsilon { 0.0 } else { value.max(0.0) };
    let overlaps = |axis: usize| gap(aabb.max[axis] - shape.min[axis]) > 0.0 && gap(shape.max[axis] - aabb.min[axis]) > 0.0;
    if (0..3).all(overlaps) {
        let mut axis = 0;
        let mut penetration = f32::MAX;
        for candidate in 0..3 {
            let overlap = (aabb.max[candidate] - shape.min[candidate]).min(shape.max[candidate] - aabb.min[candidate]);
            if overlap < penetration {
                penetration = overlap;
                axis = candidate;
            }
        }
        let sign = if shape.max[axis] - aabb.min[axis] <= aabb.max[axis] - shape.min[axis] { 1.0 } else { -1.0 };
        let push = penetration * sign;
        let mut pushed = delta;
        pushed[axis] = if push > 0.0 { delta[axis].max(push) } else { delta[axis].min(push) };
        return Clip {
            penetration,
            axis,
            plain: delta,
            pushed,
        };
    }
    let mut clipped = delta;
    for axis in 0..3 {
        clipped[axis] = clip_axis(shape, aabb, axis, delta[axis], epsilon);
    }
    Clip {
        penetration: 0.0,
        axis: 0,
        plain: clipped,
        pushed: clipped,
    }
}

fn clip_axis(shape: &Aabb, aabb: &Aabb, axis: usize, delta: f32, epsilon: f32) -> f32 {
    if delta == 0.0 {
        return 0.0;
    }
    let gap = |value: f32| if value.abs() <= epsilon { 0.0 } else { value.max(0.0) };
    let overlaps = |other: usize| gap(aabb.max[other] - shape.min[other]) > 0.0 && gap(shape.max[other] - aabb.min[other]) > 0.0;
    if !(0..3).filter(|&other| other != axis).all(overlaps) || overlaps(axis) {
        return delta;
    }
    if delta > 0.0 {
        let distance = (shape.min[axis] - aabb.max[axis]).max(0.0);
        if aabb.max[axis] - shape.min[axis] <= epsilon && delta > distance {
            return if distance <= epsilon { 0.0 } else { distance };
        }
    } else {
        let distance = (aabb.min[axis] - shape.max[axis]).max(0.0);
        if shape.max[axis] - aabb.min[axis] <= epsilon && -delta > distance {
            return if distance <= epsilon { 0.0 } else { -distance };
        }
    }
    delta
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveRequest {
    pub position: Vec3,
    pub bounds: Bounds,
    pub delta: Vec3,
    pub on_ground: bool,
    pub flying: bool,
    pub sneak_edge: bool,
    pub motion: BodyMotion,
    pub step_height: f32,
    pub depenetration: Vec3,
    pub acceptance: Option<AcceptanceRequest>,
}

#[derive(Clone, Debug)]
pub struct Collision {
    pub position: Vec3,
    pub requested: Vec3,
    pub moved: Vec3,
    pub on_ground: bool,
    pub collided_x: bool,
    pub collided_z: bool,
    pub vertical_collision: bool,
    pub unloaded: bool,
    pub stepped: bool,
    pub sneak_stopped_x: bool,
    pub sneak_stopped_z: bool,
    pub standing_on: Option<IVec3>,
    pub penetration: f32,
    pub acceptance_budget: Option<f32>,
    pub accepted_offset: Vec3,
}

impl Collision {
    pub fn horizontal_collision(&self) -> bool {
        self.collided_x || self.collided_z
    }

    pub fn unobstructed(position: Vec3, delta: Vec3) -> Self {
        Self {
            position: position + delta,
            requested: delta,
            moved: delta,
            on_ground: false,
            collided_x: false,
            collided_z: false,
            vertical_collision: false,
            unloaded: false,
            stepped: false,
            sneak_stopped_x: false,
            sneak_stopped_z: false,
            standing_on: None,
            penetration: 0.0,
            acceptance_budget: None,
            accepted_offset: Vec3::ZERO,
        }
    }
}

pub fn collide(world: &dyn CollisionWorld, parameters: &CollisionParameters, request: MoveRequest) -> Collision {
    let epsilon = parameters.clip_epsilon;
    let mut delta = request.delta;
    let limit = parameters.max_delta;
    if delta.length_squared() > limit * limit {
        delta = delta.normalize() * limit;
    }
    let before = request.bounds.at_feet(request.position);
    let step = request.step_height;
    let probe = step * parameters.sneak_edge_probe;
    let sneak_box = before.shrink(Vec3::new(parameters.sneak_edge_inset, 0.0, parameters.sneak_edge_inset));
    let fetch = [
        before.expand_towards(delta),
        before.expand_towards(Vec3::new(0.0, step, 0.0)),
        before.expand_towards(delta + Vec3::new(0.0, step, 0.0)),
        sneak_box.expand_towards(Vec3::new(delta.x, -probe, delta.z)),
    ]
    .iter()
    .fold(before, |area, other| area.union(*other));
    let body = BodyContext {
        aabb: before,
        velocity: delta,
        motion: request.motion,
    };
    let shapes = Shapes::gather_for_move(world, parameters, fetch, &body);

    let mut sneak_stopped_x = false;
    let mut sneak_stopped_z = false;
    if request.sneak_edge && request.on_ground {
        let (x, z) = sneak_edge(&shapes, &sneak_box, delta.x, delta.z, probe, parameters.sneak_edge_step);
        delta.x = x;
        delta.z = z;
        sneak_stopped_x = x.abs() <= f32::EPSILON;
        sneak_stopped_z = z.abs() <= f32::EPSILON;
    }

    let mut requested = delta;
    let limit = request.depenetration;
    let sweep = shapes.move_yxz(before, requested, limit, epsilon);
    let (mut aabb, mut moved, penetration) = (sweep.aabb, sweep.moved, sweep.penetration);
    let mut stepped = false;
    let clipped_horizontally = requested.x != moved.x || requested.z != moved.z;
    if step > 0.0 && clipped_horizontally && (request.flying || request.on_ground || (requested.y != moved.y && requested.y < 0.0)) {
        let ceiling_free = Shapes {
            shapes: shapes.shapes.iter().copied().filter(|shape| shape.aabb.min.y < before.max.y).collect(),
            unloaded: shapes.unloaded,
        };
        let raised = ceiling_free.move_yxz(before, Vec3::new(requested.x, step, requested.z), limit, epsilon);
        let (lowered, _) = ceiling_free.move_with_depenetration(&raised.aabb, Vec3::new(0.0, -raised.moved.y, 0.0), limit, epsilon);
        let lowered_box = raised.aabb.offset(lowered);
        let total = raised.moved + lowered;
        if !shapes.any_intersects(&lowered_box) && moved.x * moved.x + moved.z * moved.z < total.x * total.x + total.z * total.z {
            aabb = lowered_box;
            moved = total;
            stepped = true;
        }
    }

    let mut acceptance_budget = None;
    let mut accepted_offset = Vec3::ZERO;
    if let Some(acceptance) = &request.acceptance {
        let accepted = accept(acceptance, &shapes, aabb, requested, moved, epsilon);
        accepted_offset = accepted.aabb.feet() - aabb.feet();
        (aabb, requested, moved) = (accepted.aabb, accepted.requested, accepted.moved);
        acceptance_budget = Some(accepted.budget);
    }

    let difference = (requested - moved).abs();
    let collided_x = difference.x > f32::EPSILON;
    let collided_z = difference.z > f32::EPSILON;
    let vertical_collision = difference.y > f32::EPSILON;
    let on_ground = if vertical_collision && requested.y < 0.0 { true } else { request.on_ground && requested.y == 0.0 };

    Collision {
        position: aabb.feet(),
        requested,
        moved,
        on_ground,
        collided_x,
        collided_z,
        vertical_collision,
        unloaded: shapes.unloaded,
        stepped,
        sneak_stopped_x,
        sneak_stopped_z,
        standing_on: if on_ground { shapes.standing_on(&aabb, epsilon) } else { None },
        penetration,
        acceptance_budget,
        accepted_offset,
    }
}

fn approach(value: f32, step: f32) -> f32 {
    if value > 0.0 { (value - step).max(0.0) } else { (value + step).min(0.0) }
}

fn sneak_edge(shapes: &Shapes, sneak_box: &Aabb, mut x: f32, mut z: f32, probe: f32, step: f32) -> (f32, f32) {
    let unsupported = |x: f32, z: f32| !shapes.any_intersects(&sneak_box.offset(Vec3::new(x, -probe, z)));
    while x != 0.0 && unsupported(x, 0.0) {
        x = approach(x, step);
    }
    while z != 0.0 && unsupported(0.0, z) {
        z = approach(z, step);
    }
    while (x != 0.0 || z != 0.0) && unsupported(x, z) {
        x = approach(x, step);
        z = approach(z, step);
    }
    (x, z)
}

pub fn is_free(world: &dyn CollisionWorld, aabb: &Aabb) -> bool {
    !Shapes::gather(world, *aabb).any_intersects(aabb)
}

pub fn fits(world: &dyn CollisionWorld, bounds: Bounds, position: Vec3) -> bool {
    is_free(world, &bounds.at_feet(position).shrink(Vec3::splat(1e-3)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::vanilla;
    use std::collections::HashMap;

    const PLAYER: Bounds = Bounds { half_width: 0.3, height: 1.8 };

    #[derive(Default)]
    struct TestWorld {
        boxes: HashMap<IVec3, (Vec3, Vec3)>,
        unloaded: Vec<(i32, i32)>,
        min_height: Option<f32>,
        entities: Vec<(Vec3, Vec3)>,
    }

    impl TestWorld {
        fn block(&mut self, block: IVec3) {
            let origin = block.as_vec3();
            self.boxes.insert(block, (origin, origin + Vec3::ONE));
        }

        fn slab(&mut self, block: IVec3) {
            let origin = block.as_vec3();
            self.boxes.insert(block, (origin, origin + Vec3::new(1.0, 0.5, 1.0)));
        }

        fn floor(top: i32) -> Self {
            let mut world = Self::default();
            for y in 0..top {
                for x in -4..=4 {
                    for z in -4..=4 {
                        world.block(IVec3::new(x, y, z));
                    }
                }
            }
            world
        }
    }

    impl CollisionWorld for TestWorld {
        fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
            self.boxes.get(&block).copied()
        }

        fn properties(&self, _block: IVec3) -> crate::world::BlockProperties {
            crate::world::BlockProperties::with_friction(0.6)
        }

        fn is_loaded(&self, block: IVec3) -> bool {
            !self.unloaded.contains(&(block.x >> 4, block.z >> 4))
        }

        fn min_height(&self) -> Option<f32> {
            self.min_height
        }

        fn entity_boxes(&self, area: &Aabb, visit: &mut dyn FnMut(Vec3, Vec3)) {
            for (min, max) in &self.entities {
                if Aabb::new(*min, *max).intersects(area) {
                    visit(*min, *max);
                }
            }
        }
    }

    fn accepted_offset(world: &TestWorld, position: Vec3) -> f32 {
        let parameters = vanilla::parameters();
        let request = AcceptanceRequest {
            parameters: parameters.acceptance,
            report: crate::acceptance::ClientMove {
                position: position + Vec3::new(0.3, 0.0, 0.0),
                ..crate::acceptance::ClientMove::default()
            },
            budget: 1.0,
        };
        collide(
            world,
            &parameters.collision,
            MoveRequest {
                position,
                bounds: PLAYER,
                delta: Vec3::ZERO,
                on_ground: false,
                flying: false,
                sneak_edge: false,
                motion: BodyMotion::default(),
                step_height: parameters.body.step_height,
                depenetration: Vec3::ZERO,
                acceptance: Some(request),
            },
        )
        .moved
        .x
    }

    #[test]
    fn only_blocks_keep_the_strict_acceptance_config() {
        let world = TestWorld::floor(60);
        assert_eq!(accepted_offset(&world, Vec3::new(0.0, 60.0, 0.0)), 0.0);
    }

    #[test]
    fn unloaded_chunks_within_eight_blocks_select_the_permissive_config() {
        let mut world = TestWorld::floor(60);
        world.unloaded.push((1, 0));
        let near = Vec3::new(10.0, 60.0, 0.0);
        let near_box = PLAYER.at_feet(near);
        let body = BodyContext {
            aabb: near_box,
            velocity: Vec3::ZERO,
            motion: BodyMotion::default(),
        };
        let shapes = Shapes::gather_for_move(&world, &vanilla::parameters().collision, near_box, &body);
        assert!(shapes.has_non_block() && shapes.unloaded);
        assert!((accepted_offset(&world, near) - 0.3).abs() < 1e-5);
        assert_eq!(accepted_offset(&world, Vec3::new(-30.0, 60.0, 0.0)), 0.0);
    }

    #[test]
    fn a_fetch_box_below_the_world_selects_the_permissive_config() {
        let world = TestWorld {
            min_height: Some(-64.0),
            ..TestWorld::default()
        };
        assert!((accepted_offset(&world, Vec3::new(0.0, -70.0, 0.0)) - 0.3).abs() < 1e-5);
        assert_eq!(accepted_offset(&world, Vec3::new(0.0, 10.0, 0.0)), 0.0);
    }

    #[test]
    fn collidable_entities_select_the_permissive_config() {
        let mut world = TestWorld::floor(60);
        world.entities.push((Vec3::new(2.0, 60.0, -1.0), Vec3::new(3.0, 61.0, 1.0)));
        assert_eq!(accepted_offset(&world, Vec3::new(-3.0, 60.0, 0.0)), 0.0);
        assert!((accepted_offset(&world, Vec3::new(1.6, 60.0, 0.0)) - 0.3).abs() < 1e-5);
    }

    fn run(world: &TestWorld, position: Vec3, delta: Vec3, on_ground: bool, sneak_edge: bool) -> Collision {
        run_with_flying(world, position, delta, on_ground, false, sneak_edge)
    }

    fn run_with_flying(world: &TestWorld, position: Vec3, delta: Vec3, on_ground: bool, flying: bool, sneak_edge: bool) -> Collision {
        let parameters = vanilla::parameters();
        collide(
            world,
            &parameters.collision,
            MoveRequest {
                position,
                bounds: PLAYER,
                delta,
                on_ground,
                flying,
                sneak_edge,
                motion: BodyMotion::default(),
                step_height: parameters.body.step_height,
                depenetration: Vec3::ZERO,
                acceptance: None,
            },
        )
    }

    #[test]
    fn landing_sets_on_ground_and_vertical_collision() {
        let world = TestWorld::floor(4);
        let result = run(&world, Vec3::new(0.5, 4.3, 0.5), Vec3::new(0.0, -1.0, 0.0), false, false);
        assert!(result.on_ground && result.vertical_collision);
        assert_eq!(result.position.y, 4.0);
    }

    #[test]
    fn on_ground_survives_only_an_exactly_zero_vertical_request() {
        let world = TestWorld::floor(4);
        let standing = Vec3::new(0.5, 4.0, 0.5);
        assert!(run(&world, standing, Vec3::ZERO, true, false).on_ground);
        assert!(!run(&world, standing, Vec3::new(0.0, 0.1, 0.0), true, false).on_ground);
    }

    #[test]
    fn a_wall_stops_one_axis_only() {
        let mut world = TestWorld::default();
        for y in 0..3 {
            world.block(IVec3::new(1, y, 0));
        }
        let result = run(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(1.0, 0.0, 0.3), false, false);
        assert!(result.collided_x && !result.collided_z);
        assert!((result.position.x - 0.7).abs() < 1e-5, "{}", result.position);
        assert!((result.position.z - 0.8).abs() < 1e-5, "{}", result.position);
    }

    #[test]
    fn a_slab_is_stepped_onto() {
        let mut world = TestWorld::floor(0);
        world.slab(IVec3::new(1, 0, 0));
        let result = run(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), true, false);
        assert!(result.stepped);
        assert_eq!(result.position.y, 0.5);
        assert!(result.position.x > 0.9);
    }

    #[test]
    fn a_flying_body_steps_onto_a_slab_in_the_air() {
        let mut world = TestWorld::default();
        world.slab(IVec3::new(1, 0, 0));
        let walking = run(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), false, false);
        assert!(!walking.stepped);
        let flying = run_with_flying(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), false, true, false);
        assert!(flying.stepped);
        assert_eq!(flying.position.y, 0.5);
    }

    #[test]
    fn a_full_block_is_not_stepped_onto() {
        let mut world = TestWorld::default();
        world.block(IVec3::new(1, 0, 0));
        let result = run(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), true, false);
        assert!(!result.stepped);
        assert_eq!(result.position.y, 0.0);
    }

    #[test]
    fn sneaking_stops_at_the_edge() {
        let mut world = TestWorld::default();
        world.block(IVec3::new(0, -1, 0));
        let result = run(&world, Vec3::new(0.5, 0.0, 0.5), Vec3::new(1.0, -0.08, 0.0), true, true);
        assert!(result.position.x < 1.0 + 0.3, "{}", result.position);
        assert!(result.position.x > 1.0 - 0.3, "{}", result.position);
        assert_eq!(result.position.y, 0.0);
    }

    #[test]
    fn large_deltas_are_clamped_to_sixteen_blocks() {
        let world = TestWorld::default();
        let result = run(&world, Vec3::ZERO, Vec3::new(0.0, 0.0, 100.0), false, false);
        assert_eq!(result.position.z, 16.0);
    }

    #[test]
    fn shrink_collapses_inverted_axes_to_the_centre() {
        let aabb = Aabb::new(Vec3::ZERO, Vec3::new(1.0, 0.5, 1.0)).shrink(Vec3::new(0.0, 0.4, 0.0));
        assert_eq!(aabb.min.y, 0.25);
        assert_eq!(aabb.max.y, 0.25);
    }
}
