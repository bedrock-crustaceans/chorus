use crate::world::CollisionWorld;
use glam::{IVec3, Vec2, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub half_width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collision {
    pub position: Vec3,
    pub velocity: Vec3,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
}

impl Collision {
    pub fn unobstructed(position: Vec3, velocity: Vec3) -> Self {
        Self {
            position: position + velocity,
            velocity,
            on_ground: false,
            horizontal_collision: false,
            vertical_collision: false,
        }
    }
}

pub fn fits(world: &dyn CollisionWorld, bounds: Bounds, position: Vec3) -> bool {
    const MARGIN: f32 = 1e-3;
    let half = Vec3::new(bounds.half_width - MARGIN, 0.0, bounds.half_width - MARGIN);
    let min = position - half + Vec3::new(0.0, MARGIN, 0.0);
    let max = position + half + Vec3::new(0.0, bounds.height - MARGIN, 0.0);
    let from = min.floor().as_ivec3();
    let to = max.floor().as_ivec3();
    for x in from.x..=to.x {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                let mut blocked = false;
                world.collision_boxes(IVec3::new(x, y, z), &mut |block_min, block_max| {
                    blocked |= (0..3).all(|axis| min[axis] < block_max[axis] && max[axis] > block_min[axis]);
                });
                if blocked {
                    return false;
                }
            }
        }
    }
    true
}

pub fn collide(world: &dyn CollisionWorld, bounds: Bounds, step_height: f32, position: Vec3, mut velocity: Vec3, mut on_ground: bool) -> Collision {
    let half = Vec3::new(bounds.half_width, 0.0, bounds.half_width);
    let min = |pos: Vec3| pos - half;
    let max = |pos: Vec3| pos + half + Vec3::new(0.0, bounds.height, 0.0);

    let original_velocity = velocity;
    let mut pos = position;

    let y_moved = sweep_axis(world, min(pos), max(pos), 1, velocity.y);
    let y_collision = y_moved != velocity.y;
    velocity.y = y_moved;
    pos.y += y_moved;

    let x_moved = sweep_axis(world, min(pos), max(pos), 0, velocity.x);
    let x_collision = x_moved != velocity.x;
    velocity.x = x_moved;
    pos.x += x_moved;

    let z_moved = sweep_axis(world, min(pos), max(pos), 2, velocity.z);
    let z_collision = z_moved != velocity.z;
    velocity.z = z_moved;
    pos.z += z_moved;

    on_ground = (y_collision && original_velocity.y < 0.0) || (on_ground && !y_collision && original_velocity.y.abs() <= 1e-5);

    if on_ground
        && (x_collision || z_collision)
        && let Some(stepped) = try_step(world, bounds, step_height, position, original_velocity)
    {
        let horizontal_gain = Vec2::new(stepped.0.x - position.x, stepped.0.z - position.z).length_squared();
        let current_gain = Vec2::new(pos.x - position.x, pos.z - position.z).length_squared();
        if horizontal_gain > current_gain {
            pos = stepped.0;
            velocity = stepped.1;
        }
    }

    Collision {
        position: pos,
        velocity,
        on_ground,
        horizontal_collision: x_collision || z_collision,
        vertical_collision: y_collision,
    }
}

fn sweep_axis(world: &dyn CollisionWorld, min: Vec3, max: Vec3, axis: usize, delta: f32) -> f32 {
    if delta == 0.0 {
        return 0.0;
    }
    let (mut swept_min, mut swept_max) = (min, max);
    if delta < 0.0 {
        swept_min[axis] += delta;
    } else {
        swept_max[axis] += delta;
    }
    let from = (swept_min - Vec3::splat(0.5)).floor().as_ivec3();
    let to = (swept_max + Vec3::splat(0.5)).floor().as_ivec3();
    let mut allowed = delta;
    for x in from.x..=to.x {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                world.collision_boxes(IVec3::new(x, y, z), &mut |block_min, block_max| {
                    let overlaps = (0..3).filter(|&other| other != axis).all(|other| min[other] < block_max[other] && max[other] > block_min[other]);
                    if !overlaps {
                        return;
                    }
                    if delta > 0.0 && block_min[axis] >= max[axis] {
                        allowed = allowed.min(block_min[axis] - max[axis]);
                    } else if delta < 0.0 && block_max[axis] <= min[axis] {
                        allowed = allowed.max(block_max[axis] - min[axis]);
                    }
                });
            }
        }
    }
    allowed
}

fn try_step(world: &dyn CollisionWorld, bounds: Bounds, step_height: f32, position: Vec3, velocity: Vec3) -> Option<(Vec3, Vec3)> {
    let half = Vec3::new(bounds.half_width, 0.0, bounds.half_width);
    let min = |pos: Vec3| pos - half;
    let max = |pos: Vec3| pos + half + Vec3::new(0.0, bounds.height, 0.0);

    let up = sweep_axis(world, min(position), max(position), 1, step_height);
    if up < step_height - 1e-3 {
        return None;
    }
    let mut step_pos = position + Vec3::new(0.0, up, 0.0);

    let x = sweep_axis(world, min(step_pos), max(step_pos), 0, velocity.x);
    step_pos.x += x;

    let z = sweep_axis(world, min(step_pos), max(step_pos), 2, velocity.z);
    step_pos.z += z;

    let down = sweep_axis(world, min(step_pos), max(step_pos), 1, -step_height);
    step_pos.y += down;

    if step_pos.y <= position.y + 1e-4 {
        return None;
    }

    Some((step_pos, Vec3::new(x, 0.0, z)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: Bounds = Bounds { half_width: 0.3, height: 1.8 };
    const STEP_HEIGHT: f32 = 0.5625;
    use std::collections::HashMap;

    struct TestWorld {
        boxes: HashMap<IVec3, (Vec3, Vec3)>,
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
            let mut world = Self { boxes: HashMap::new() };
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
    }

    #[test]
    fn a_falling_body_lands_on_the_floor() {
        let world = TestWorld::floor(4);
        let mut position = Vec3::new(0.5, 10.0, 0.5);
        let mut velocity = Vec3::new(0.0, -1.0, 0.0);
        let mut on_ground = false;
        for _ in 0..20 {
            let result = collide(&world, PLAYER, STEP_HEIGHT, position, velocity, on_ground);
            position = result.position;
            velocity = result.velocity;
            on_ground = result.on_ground;
        }
        assert!(on_ground);
        assert!((position.y - 4.0).abs() < 1e-4, "landed at {}", position);
    }

    #[test]
    fn a_wall_stops_horizontal_motion() {
        let mut world = TestWorld { boxes: HashMap::new() };
        for y in 0..3 {
            world.block(IVec3::new(1, y, 0));
        }
        let result = collide(&world, PLAYER, STEP_HEIGHT, Vec3::new(0.5, 0.0, 0.5), Vec3::new(1.0, 0.0, 0.0), true);
        assert!(result.horizontal_collision);
        assert!(result.position.x < 1.0 - 0.3 + 1e-3, "position {}", result.position);
    }

    #[test]
    fn a_slab_is_climbed() {
        let mut world = TestWorld { boxes: HashMap::new() };
        world.slab(IVec3::new(1, 0, 0));
        let result = collide(&world, PLAYER, STEP_HEIGHT, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), true);
        assert!((result.position.y - 0.5).abs() < 1e-3, "stepped to {}", result.position);
        assert!(result.position.x > 0.9, "moved over the slab to {}", result.position);
    }

    #[test]
    fn a_full_block_is_not_climbed() {
        let mut world = TestWorld { boxes: HashMap::new() };
        world.block(IVec3::new(1, 0, 0));
        let result = collide(&world, PLAYER, STEP_HEIGHT, Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.0, 0.0), true);
        assert!(result.position.y < 1e-3, "should not step a full block, got {}", result.position);
    }
}
