use crate::actor::physics::{MovingShapes, collision_box_of, collision_volumes_of};
use crate::block::BlockId;
use crate::block::component::bounce_component::BounceComponent;
use crate::block::component::climbable_component::ClimbableComponent;
use crate::block::component::collision_box_component::{CollidingEntity, CollisionBoxComponent};
use crate::block::component::collision_boxes_component::CollisionBoxesComponent;
use crate::block::component::friction_component::FrictionComponent;
use crate::block::component::liquid_component::liquid_of;
use crate::block::component::liquid_detection_component::LiquidType;
use crate::block::component::movement_component::MovementComponent;
use crate::block::component::solid_component::SolidComponent;
use crate::block::component::velocity_scale_component::VelocityScaleComponent;
use crate::block::state::block_state::BlockState;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::math::Aabb;
use crate::movement::{BlockProperties, BodyContext, BubbleColumn, CollisionWorld, Fluid, Liquid};
use crate::registry::block_registry::BlockRegistry;
use glam::{IVec3, Vec3};

pub struct LevelCollision<'a> {
    pub level: &'a dyn DimensionAccess,
    pub blocks: &'a BlockRegistry,
    pub dimension: DimensionId,
    pub air: Option<BlockId>,
    pub moving: Option<&'a MovingShapes>,
    pub collidables: &'a [CollidableBox],
}

#[derive(Clone, Copy, Debug)]
pub struct CollidableBox {
    pub dimension: DimensionId,
    pub min: Vec3,
    pub max: Vec3,
}

impl LevelCollision<'_> {
    fn liquid(&self, id: BlockId) -> Option<Liquid> {
        let found = liquid_of(self.blocks, id)?;
        let fluid = if found.component.liquid_type == LiquidType::WATER {
            Fluid::Water
        } else if found.component.liquid_type == LiquidType::LAVA {
            Fluid::Lava
        } else {
            return None;
        };
        Some(Liquid { fluid, depth: found.depth })
    }

    fn layer_liquid(&self, block: IVec3, layer: usize) -> Option<Liquid> {
        self.level.get_block(self.dimension, block.into(), layer).and_then(|id| self.liquid(id))
    }

    fn is_unloaded(&self, block: IVec3) -> bool {
        self.level.dimension(self.dimension).is_none_or(|dimension| dimension.get_chunk(block.x >> 4, block.z >> 4).is_none())
    }
}

impl CollisionWorld for LevelCollision<'_> {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        if let Some(shape) = self.moving.and_then(|moving| moving.get(self.dimension, block)) {
            return shape;
        }
        let Some(id) = self.level.get_block(self.dimension, block.into(), 0) else {
            return self.is_unloaded(block).then(|| (block.as_vec3(), block.as_vec3() + Vec3::ONE));
        };
        collision_box_of(self.blocks, id, self.air, block)
    }

    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        if let Some(shape) = self.moving.and_then(|moving| moving.get(self.dimension, block)) {
            if let Some((min, max)) = shape {
                visit(min, max);
            }
            return;
        }
        match self.level.get_block(self.dimension, block.into(), 0) {
            Some(id) => collision_volumes_of(self.blocks, id, self.air, block, visit),
            None => {
                if let Some((min, max)) = self.collision_box(block) {
                    visit(min, max);
                }
            }
        }
    }

    fn body_collision_boxes(&self, block: IVec3, body: &BodyContext, visit: &mut dyn FnMut(Vec3, Vec3)) {
        let conditional = self
            .level
            .get_block(self.dimension, block.into(), 0)
            .filter(|_| self.moving.and_then(|moving| moving.get(self.dimension, block)).is_none())
            .and_then(|id| self.blocks.get_components(id))
            .filter(|components| !components.contains::<CollisionBoxesComponent>())
            .and_then(|components| components.get::<CollisionBoxComponent>())
            .filter(|collision| collision.is_dynamic());
        match conditional {
            Some(collision) => {
                let entity = CollidingEntity {
                    bounds: body.aabb,
                    velocity: body.velocity,
                    fall_distance: body.motion.fall_distance,
                    sneaking: body.motion.sneaking,
                    descending: body.motion.descending,
                };
                if let Some(shape) = collision.shape(block, Some(entity)) {
                    let origin = block.as_vec3();
                    visit(origin + shape.min, origin + shape.max);
                }
            }
            None => self.collision_boxes(block, visit),
        }
    }

    fn properties(&self, block: IVec3) -> BlockProperties {
        let Some(id) = self.level.get_block(self.dimension, block.into(), 0) else {
            return BlockProperties::with_friction(FrictionComponent::DEFAULT);
        };
        if Some(id) == self.air {
            return BlockProperties {
                liquid: self.layer_liquid(block, 1),
                ..BlockProperties::AIR
            };
        }
        let Some(components) = self.blocks.get_components(id) else {
            return BlockProperties::with_friction(FrictionComponent::DEFAULT);
        };
        let movement = components.get::<MovementComponent>().cloned().unwrap_or(MovementComponent::DEFAULT);
        let liquid = self.liquid(id).or_else(|| self.layer_liquid(block, 1));
        let blocks_motion = liquid.is_none() && self.collision_box(block).is_some();
        BlockProperties {
            friction: components.get::<FrictionComponent>().map_or(FrictionComponent::DEFAULT, |friction| friction.friction),
            climbable: components.get::<ClimbableComponent>().is_some_and(|climbable| climbable.climbable),
            hoverable: movement.hoverable,
            ascendable: movement.ascendable,
            powder_snow: movement.climbable_with_powder_snow_gear,
            liquid,
            solid: components.get::<SolidComponent>().is_none_or(|component| component.solid),
            blocks_motion,
            slowdown: components.get::<VelocityScaleComponent>().map(|scale| scale.scale),
            bounciness: components.get::<BounceComponent>().map_or(0.0, |bounce| bounce.bounciness),
            stand_on_slowdown: movement.stand_on_slowdown,
            prevents_jumping: movement.prevents_jumping,
            carpet_like: movement.jump_check_below,
            honey_slide: movement.side_slide,
            ground_speed_friction_scale: movement.ground_speed_friction_scale,
            soul_speed_surface: movement.soul_speed_surface,
            bubble_column: movement.bubble_column_drag_state.as_ref().map(|state| BubbleColumn {
                drag_down: self
                    .blocks
                    .get_permutation(id)
                    .is_some_and(|permutation| matches!(permutation.get_state_value(state.as_ref()), Some(BlockState::Bool(true)))),
            }),
            is_air: false,
        }
    }

    fn is_loaded(&self, block: IVec3) -> bool {
        !self.is_unloaded(block)
    }

    fn min_height(&self) -> Option<f32> {
        self.level.dimension(self.dimension).map(|dimension| dimension.definition().min_y as f32)
    }

    fn entity_boxes(&self, area: &Aabb, visit: &mut dyn FnMut(Vec3, Vec3)) {
        for collidable in self.collidables.iter().filter(|collidable| collidable.dimension == self.dimension) {
            if Aabb::new(collidable.min, collidable.max).intersects(area) {
                visit(collidable.min, collidable.max);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Dimension;
    use crate::movement::BodyMotion;

    #[test]
    fn unloaded_chunks_collide_but_heights_outside_the_world_do_not() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let level = crate::block_edit::tests::flat_dimension(&blocks);
        let world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
            collidables: &[],
        };

        assert_eq!(world.collision_box(IVec3::new(40, 70, 4)), Some((Vec3::new(40.0, 70.0, 4.0), Vec3::new(41.0, 71.0, 5.0))));
        assert_eq!(world.collision_box(IVec3::new(4, 70, 4)), None);
        assert_eq!(world.collision_box(IVec3::new(4, 1000, 4)), None);
    }

    #[test]
    fn stairs_collide_as_a_slab_and_a_step_not_as_their_bounding_cube() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = crate::block_edit::tests::flat_dimension(&blocks);
        let stairs = blocks
            .get_block_id_with_states(
                "minecraft:polished_andesite_stairs",
                &[("weirdo_direction", 2.into()), ("upside_down_bit", false.into()), ("minecraft:corner", "none".into())],
            )
            .expect("stairs");
        let cell = IVec3::new(4, 4, 4);
        assert!(level.set_block(cell.into(), 0, stairs));
        let world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
            collidables: &[],
        };

        let mut shapes = Vec::new();
        world.collision_boxes(cell, &mut |min, max| shapes.push((min - cell.as_vec3(), max - cell.as_vec3())));
        assert_eq!(shapes, vec![(Vec3::ZERO, Vec3::new(1.0, 0.5, 1.0)), (Vec3::new(0.0, 0.5, 0.5), Vec3::ONE)]);
        assert_eq!(world.collision_box(cell), Some((cell.as_vec3(), cell.as_vec3() + Vec3::ONE)));
    }

    fn vanilla_world() -> (Dimension, BlockRegistry) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        (crate::block_edit::tests::flat_dimension(&blocks), blocks)
    }

    fn assert_collides_as((level, blocks): &mut (Dimension, BlockRegistry), (name, states): (&str, &[(&str, BlockState)]), (x, z): (i32, i32), min: Vec3, max: Vec3) {
        let block = blocks.get_block_id_with_states(name, states).expect("block");
        let cell = IVec3::new(x, 4, z);
        assert!(level.set_block(cell.into(), 0, block));
        let world = LevelCollision {
            level: &*level,
            blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
            collidables: &[],
        };
        let mut shapes = Vec::new();
        world.collision_boxes(cell, &mut |min, max| shapes.push((min - cell.as_vec3(), max - cell.as_vec3())));
        let [(actual_min, actual_max)] = shapes[..] else { panic!("{name}: {shapes:?}") };
        assert!(actual_min.abs_diff_eq(min, 1e-5) && actual_max.abs_diff_eq(max, 1e-5), "{name}: {actual_min} {actual_max}");
    }

    #[test]
    fn spikes_collide_at_the_offset_of_their_column() {
        let mut world = vanilla_world();
        let base = [("dripstone_thickness", "base".into()), ("hanging", false.into())];
        for name in ["minecraft:pointed_dripstone", "minecraft:sulfur_spike"] {
            assert_collides_as(&mut world, (name, &base), (0, 0), Vec3::new(0.033333, 0.0, 0.066667), Vec3::new(0.783333, 1.0, 0.816667));
            assert_collides_as(&mut world, (name, &base), (1, 0), Vec3::new(0.25, 0.0, 0.116667), Vec3::new(1.0, 1.0, 0.866667));
            assert_collides_as(&mut world, (name, &base), (0, 1), Vec3::new(0.233333, 0.0, 0.15), Vec3::new(0.983333, 1.0, 0.9));
        }
        assert_collides_as(&mut world, ("minecraft:icicle", &base), (1, 0), Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.875));
    }

    #[test]
    fn bamboo_collides_as_its_stalk_at_the_offset_of_its_column() {
        let mut world = vanilla_world();
        for (thickness, width) in [("thin", 0.125), ("thick", 0.1875)] {
            let min = Vec3::new(0.316667, 0.0, 0.383333);
            assert_collides_as(
                &mut world,
                ("minecraft:bamboo", &[("bamboo_stalk_thickness", thickness.into())]),
                (0, 0),
                min,
                min + Vec3::new(width, 1.0, width),
            );
        }
    }

    fn scaffolding_world(stability: i32, bottom: bool) -> (Dimension, BlockRegistry, IVec3) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = crate::block_edit::tests::flat_dimension(&blocks);
        let scaffolding = blocks
            .get_block_id_with_states(
                "minecraft:scaffolding",
                &[("stability", stability.into()), ("bottom", bottom.into()), ("stability_check", false.into())],
            )
            .expect("scaffolding");
        let cell = IVec3::new(4, 4, 4);
        assert!(level.set_block(cell.into(), 0, scaffolding));
        (level, blocks, cell)
    }

    fn shapes_for(level: &dyn DimensionAccess, blocks: &BlockRegistry, cell: IVec3, feet: Vec3, descending: bool) -> Vec<(Vec3, Vec3)> {
        let world = LevelCollision {
            level,
            blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
            collidables: &[],
        };
        let body = BodyContext {
            aabb: Aabb::from_feet(feet, 0.3, 1.8),
            velocity: Vec3::ZERO,
            motion: BodyMotion { descending, ..BodyMotion::default() },
        };
        let mut shapes = Vec::new();
        world.body_collision_boxes(cell, &body, &mut |min, max| shapes.push((min, max)));
        shapes
    }

    fn full_cell(cell: IVec3) -> Vec<(Vec3, Vec3)> {
        vec![(cell.as_vec3(), cell.as_vec3() + Vec3::ONE)]
    }

    #[test]
    fn scaffolding_is_solid_to_a_body_standing_on_top() {
        let (level, blocks, cell) = scaffolding_world(0, false);
        assert_eq!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 5.0, 4.5), false), full_cell(cell));
        assert_eq!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 6.0, 4.5), false), full_cell(cell));
    }

    #[test]
    fn a_descending_body_passes_through_the_top_of_scaffolding() {
        let (level, blocks, cell) = scaffolding_world(0, false);
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 5.0, 4.5), true).is_empty());
    }

    #[test]
    fn a_body_inside_or_below_scaffolding_passes_through() {
        let (level, blocks, cell) = scaffolding_world(0, false);
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 4.0, 4.5), false).is_empty());
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 4.5, 4.5), false).is_empty());
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 3.0, 4.5), false).is_empty());
    }

    #[test]
    fn scaffolding_is_not_solid_to_a_body_beside_it() {
        let (level, blocks, cell) = scaffolding_world(0, false);
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(6.5, 5.0, 4.5), false).is_empty());
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 5.0, 2.5), false).is_empty());
    }

    #[test]
    fn collapsing_scaffolding_has_no_collision_and_the_bottom_flag_changes_nothing() {
        let (level, blocks, cell) = scaffolding_world(7, true);
        assert!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 5.0, 4.5), false).is_empty());
        let (level, blocks, cell) = scaffolding_world(3, true);
        assert_eq!(shapes_for(&level, &blocks, cell, Vec3::new(4.5, 5.0, 4.5), false), full_cell(cell));
    }

    #[test]
    fn scaffolding_without_a_body_has_no_collision() {
        let (level, blocks, cell) = scaffolding_world(0, false);
        let world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
            collidables: &[],
        };
        assert_eq!(world.collision_box(cell), None);
        let scaffolding = blocks
            .get_components(level.get_block(cell.into(), 0).expect("block"))
            .and_then(|components| components.get::<CollisionBoxComponent>())
            .expect("box");
        assert!(scaffolding.is_dynamic() && scaffolding.shape(cell, None).is_none());
        let mut shapes = Vec::new();
        world.collision_boxes(cell, &mut |min, max| shapes.push((min, max)));
        assert!(shapes.is_empty());
    }
}
