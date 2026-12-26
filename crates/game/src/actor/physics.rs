use crate::actor::locomotion::MobMovement;
use crate::actor::ticking::Active;
use crate::block::BlockId;
use crate::block::component::collision_box_component::CollisionBoxComponent;
use crate::block::component::collision_boxes_component::CollisionBoxesComponent;
use crate::block::component::friction_component::FrictionComponent;
use crate::block::component::random_offset_component::RandomOffsetComponent;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::{DimensionAccess, Dimensions};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Component, Query, Res, Resource, With, Without};
use glam::{IVec3, Vec3};
use std::collections::HashMap;

const STEP_HEIGHT: f32 = 1.0;

#[derive(Component, Clone, Copy, Debug)]
pub struct Physics {
    pub width: f32,
    pub height: f32,
    pub gravity: f32,
    pub drag: f32,
    pub on_ground: bool,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct BlocksBuilding;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct OwnMotion;

#[derive(Component, Clone, Copy, Debug)]
pub struct Collidable {
    pub width: f32,
    pub height: f32,
}

impl Collidable {
    pub fn bounds(&self, feet: Vec3) -> (Vec3, Vec3) {
        let half = Vec3::new(self.width * 0.5, 0.0, self.width * 0.5);
        (feet - half, feet + half + Vec3::new(0.0, self.height, 0.0))
    }
}

#[derive(Resource, Default)]
pub struct MovingShapes(HashMap<(DimensionId, IVec3), Option<(Vec3, Vec3)>>);

impl MovingShapes {
    pub fn get(&self, dimension: DimensionId, block: IVec3) -> Option<Option<(Vec3, Vec3)>> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&(dimension, block)).copied()
    }

    pub fn set(&mut self, dimension: DimensionId, block: IVec3, shape: Option<(Vec3, Vec3)>) {
        self.0.insert((dimension, block), shape);
    }

    pub fn retain(&mut self, mut keep: impl FnMut(DimensionId, IVec3) -> bool) {
        self.0.retain(|(dimension, block), _| keep(*dimension, *block));
    }
}

impl Physics {
    pub const fn new(width: f32, height: f32, gravity: f32, drag: f32) -> Self {
        Self {
            width,
            height,
            gravity,
            drag,
            on_ground: false,
        }
    }

    pub const fn item() -> Self {
        Self::new(0.25, 0.25, 0.04, 0.98)
    }
}

pub struct BlockCollision<'a> {
    pub level: &'a dyn DimensionAccess,
    pub blocks: &'a BlockRegistry,
    pub dimension: DimensionId,
    pub air: Option<BlockId>,
    pub moving: Option<&'a MovingShapes>,
}

pub fn collision_box_of(blocks: &BlockRegistry, id: BlockId, air: Option<BlockId>, position: IVec3) -> Option<(Vec3, Vec3)> {
    let origin = position.as_vec3();
    if Some(id) == air {
        return None;
    }
    if let Some(volumes) = blocks.get_components(id).and_then(|components| components.get::<CollisionBoxesComponent>()) {
        return volumes.bounds().map(|(min, max)| (origin + min, origin + max));
    }
    match blocks.get_components(id).and_then(|components| components.get::<CollisionBoxComponent>()) {
        Some(collision) => {
            let offset = blocks.component::<RandomOffsetComponent>(id).map_or(Vec3::ZERO, |random| random.offset(position));
            collision.shape(position, None).map(|shape| (origin + shape.min + offset, origin + shape.max + offset))
        }
        None => Some((origin, origin + Vec3::ONE)),
    }
}

pub fn collision_volumes_of(blocks: &BlockRegistry, id: BlockId, air: Option<BlockId>, position: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
    let origin = position.as_vec3();
    match blocks.get_components(id).and_then(|components| components.get::<CollisionBoxesComponent>()) {
        Some(volumes) if Some(id) != air => {
            for volume in volumes.volumes.iter() {
                visit(origin + volume.origin, origin + volume.origin + volume.size);
            }
        }
        _ => {
            if let Some((min, max)) = collision_box_of(blocks, id, air, position) {
                visit(min, max);
            }
        }
    }
}

impl BlockCollision<'_> {
    pub fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        if let Some(shape) = self.moving.and_then(|moving| moving.get(self.dimension, block)) {
            return shape;
        }
        let origin = block.as_vec3();
        let Some(id) = self.level.get_block(self.dimension, block.into(), 0) else {
            return Some((origin, origin + Vec3::ONE));
        };
        collision_box_of(self.blocks, id, self.air, block)
    }

    pub fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if let Some(shape) = self.moving.and_then(|moving| moving.get(self.dimension, block)) {
            if let Some((min, max)) = shape {
                visit(min, max);
            }
            return;
        }
        match self.level.get_block(self.dimension, block.into(), 0) {
            Some(id) => collision_volumes_of(self.blocks, id, self.air, block, visit),
            None => {
                let origin = block.as_vec3();
                visit(origin, origin + Vec3::ONE);
            }
        }
    }

    fn friction(&self, block: IVec3) -> f32 {
        self.level
            .get_block(self.dimension, block.into(), 0)
            .and_then(|id| self.blocks.get_components(id))
            .and_then(|components| components.get::<FrictionComponent>())
            .map_or(FrictionComponent::DEFAULT, |friction| friction.friction)
    }

    fn sweep(&self, min: Vec3, max: Vec3, axis: usize, delta: f32) -> f32 {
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
                    self.collision_boxes(IVec3::new(x, y, z), &mut |block_min, block_max| {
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

    fn slide(&self, physics: &Physics, position: Vec3, delta: Vec3) -> Vec3 {
        let half = Vec3::new(physics.width / 2.0, 0.0, physics.width / 2.0);
        let mut moved = position;
        for axis in [0, 2] {
            let (min, max) = (moved - half, moved + half + Vec3::new(0.0, physics.height, 0.0));
            moved[axis] += self.sweep(min, max, axis, delta[axis]);
        }
        moved
    }

    pub fn walk(&self, physics: &Physics, position: Vec3, delta: Vec3) -> Vec3 {
        let flat = self.slide(physics, position, delta);
        let gained = |end: Vec3| (end - position).with_y(0.0).length();
        if !physics.on_ground || gained(flat) >= delta.with_y(0.0).length() - 1e-4 {
            return flat;
        }
        let half = Vec3::new(physics.width / 2.0, 0.0, physics.width / 2.0);
        let (min, max) = (position - half, position + half + Vec3::new(0.0, physics.height, 0.0));
        if self.sweep(min, max, 1, STEP_HEIGHT) < STEP_HEIGHT {
            return flat;
        }
        let raised = self.slide(physics, position + Vec3::new(0.0, STEP_HEIGHT, 0.0), delta);
        if gained(raised) > gained(flat) { raised } else { flat }
    }

    pub fn shift(&self, physics: &Physics, position: Vec3, delta: Vec3) -> (Vec3, [bool; 3]) {
        let half = Vec3::new(physics.width / 2.0, 0.0, physics.width / 2.0);
        let mut moved = position;
        let mut blocked = [false; 3];
        for axis in [1, 0, 2] {
            let (min, max) = (moved - half, moved + half + Vec3::new(0.0, physics.height, 0.0));
            let allowed = self.sweep(min, max, axis, delta[axis]);
            blocked[axis] = allowed != delta[axis];
            moved[axis] += allowed;
        }
        (moved, blocked)
    }

    pub fn step(&self, physics: &Physics, position: &mut Vec3, velocity: &mut Vec3) -> bool {
        velocity.y -= physics.gravity;

        let half = Vec3::new(physics.width / 2.0, 0.0, physics.width / 2.0);
        let mut on_ground = false;
        for axis in [1, 0, 2] {
            let (min, max) = (*position - half, *position + half + Vec3::new(0.0, physics.height, 0.0));
            let moved = self.sweep(min, max, axis, velocity[axis]);
            if moved != velocity[axis] {
                on_ground |= axis == 1 && velocity[axis] < 0.0;
                velocity[axis] = if axis == 1 && on_ground { velocity[axis] * -0.5 } else { 0.0 };
                if axis == 1 && velocity[axis].abs() < 0.05 {
                    velocity[axis] = 0.0;
                }
            }
            position[axis] += moved;
        }

        let friction = if on_ground {
            self.friction((*position - Vec3::new(0.0, 0.01, 0.0)).floor().as_ivec3()) * physics.drag
        } else {
            physics.drag
        };
        *velocity *= Vec3::new(friction, physics.drag, friction);
        if velocity.x.abs() < 1e-3 {
            velocity.x = 0.0;
        }
        if velocity.z.abs() < 1e-3 {
            velocity.z = 0.0;
        }
        on_ground
    }
}

pub fn apply_physics(
    mut entities: Query<(&mut Transform, &mut Physics, &DimensionId), (Without<MobMovement>, Without<OwnMotion>, With<Active>)>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    moving: Option<Res<MovingShapes>>,
) {
    let Some(level) = level else { return };
    let air = Some(blocks.air());
    for (mut transform, mut physics, dimension) in &mut entities {
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: *dimension,
            air,
            moving: moving.as_deref(),
        };
        let below = (transform.position - Vec3::new(0.0, 0.01, 0.0)).floor().as_ivec3();
        if physics.on_ground && transform.velocity.length_squared() < 1e-6 && collision.collision_box(below).is_some() {
            continue;
        }

        let (mut position, mut velocity) = (transform.position, transform.velocity);
        let on_ground = collision.step(&physics, &mut position, &mut velocity);
        physics.on_ground = on_ground;
        if position == transform.position && velocity == transform.velocity {
            continue;
        }
        transform.position = position;
        transform.velocity = velocity;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::level::Dimension;
    use crate::level::dimension_type::DimensionType;
    use crate::math::BlockPos;
    use crate::worldgen::flat::{FlatGenerator, FlatLayer};

    pub(crate) fn flat_dimension(blocks: &BlockRegistry, top: &str) -> Dimension {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let id = |name: &str| blocks.get_block_id(name).expect(name);
        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![
                    FlatLayer {
                        block_id: id("minecraft:stone").raw(),
                        height: 3,
                    },
                    FlatLayer { block_id: id(top).raw(), height: 1 },
                ],
                biome: 1,
                air_id: id("minecraft:air").raw(),
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        dimension
    }

    fn drop_item(top: &str, start: Vec3, velocity: Vec3) -> (Vec3, Vec3, bool, usize) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let dimension = flat_dimension(&blocks, top);
        let collision = BlockCollision {
            level: &dimension,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
        };
        let (mut position, mut velocity, mut on_ground) = (start, velocity, false);
        let mut ticks = 0;
        while ticks < 400 && !(on_ground && velocity == Vec3::ZERO) {
            on_ground = collision.step(&Physics::item(), &mut position, &mut velocity);
            ticks += 1;
        }
        (position, velocity, on_ground, ticks)
    }

    #[test]
    fn items_fall_and_settle_on_the_surface() {
        let (position, velocity, on_ground, ticks) = drop_item("minecraft:grass_block", Vec3::new(8.5, 10.0, 8.5), Vec3::new(0.05, 0.2, 0.0));
        assert!(on_ground, "settled after {ticks} ticks at {position}");
        assert_eq!(velocity, Vec3::ZERO);
        assert!((position.y - 4.0).abs() < 1e-4, "resting on top of the 4 block floor, got {position}");
        assert!(ticks < 100, "took {ticks} ticks to settle");
    }

    #[test]
    fn ice_lets_items_slide_further() {
        let start = Vec3::new(1.5, 4.0, 8.5);
        let (on_grass, ..) = drop_item("minecraft:grass_block", start, Vec3::new(0.2, 0.0, 0.0));
        let (on_ice, ..) = drop_item("minecraft:ice", start, Vec3::new(0.2, 0.0, 0.0));
        let (grass, ice) = (on_grass.x - start.x, on_ice.x - start.x);
        assert!(grass > 0.2 && grass < 1.0, "grass slid {grass}");
        assert!(ice > grass * 4.0, "grass slid {grass}, ice slid {ice}");
    }

    #[test]
    fn walking_steps_up_one_block_but_not_two() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut dimension = flat_dimension(&blocks, "minecraft:grass_block");
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        dimension.set_block(BlockPos::new(10, 4, 8), 0, stone);
        dimension.set_block(BlockPos::new(5, 4, 8), 0, stone);
        dimension.set_block(BlockPos::new(5, 5, 8), 0, stone);
        let collision = BlockCollision {
            level: &dimension,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
        };
        let mut physics = Physics::new(0.6, 1.8, 0.08, 0.98);
        physics.on_ground = true;

        let mut position = Vec3::new(8.5, 4.0, 8.5);
        for _ in 0..10 {
            position = collision.walk(&physics, position, Vec3::new(0.25, 0.0, 0.0));
        }
        assert!(position.x > 10.5 && (position.y - 5.0).abs() < 1e-4, "stepped to {position}");

        let mut position = Vec3::new(8.5, 4.0, 8.5);
        for _ in 0..10 {
            position = collision.walk(&physics, position, Vec3::new(-0.25, 0.0, 0.0));
        }
        assert!(position.x > 5.9 && (position.y - 4.0).abs() < 1e-4, "stopped at {position}");
    }
}
