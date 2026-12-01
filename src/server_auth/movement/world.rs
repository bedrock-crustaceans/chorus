use crate::block::component::bounce_component::BounceComponent;
use crate::block::component::climbable_component::ClimbableComponent;
use crate::block::component::collision_box_component::CollisionBoxComponent;
use crate::block::component::collision_boxes_component::CollisionBoxesComponent;
use crate::block::component::fluid_component::FluidComponent;
use crate::block::component::friction_component::FrictionComponent;
use crate::block::component::velocity_scale_component::VelocityScaleComponent;
use crate::block::tick::vanilla::liquid;
use crate::level::Level;
use crate::movement::{BlockProperties, CollisionWorld, Fluid};
use crate::registry::block_registry::BlockRegistry;
use glam::{IVec3, Vec3};

pub struct LevelCollision<'a> {
    pub level: &'a Level,
    pub blocks: &'a BlockRegistry,
    pub dimension: i32,
    pub air: Option<i32>,
}

impl LevelCollision<'_> {
    fn is_unloaded(&self, block: IVec3) -> bool {
        self.level.dimension(self.dimension).is_none_or(|dimension| dimension.get_chunk(block.x >> 4, block.z >> 4).is_none())
    }
}

impl CollisionWorld for LevelCollision<'_> {
    fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
        let Some(id) = self.level.get_block(self.dimension, block.x, block.y, block.z, 0) else {
            return self.is_unloaded(block).then(|| (block.as_vec3(), block.as_vec3() + Vec3::ONE));
        };
        if Some(id) == self.air {
            return None;
        }
        let origin = block.as_vec3();
        if let Some(volumes) = self.blocks.get_components(id).and_then(|components| components.get::<CollisionBoxesComponent>()) {
            return volumes.bounds().map(|(min, max)| (origin + min, origin + max));
        }
        match self.blocks.get_components(id).and_then(|components| components.get::<CollisionBoxComponent>()) {
            Some(collision) if !collision.enabled => None,
            Some(collision) => Some((origin + collision.origin, origin + collision.origin + collision.size)),
            None => Some((origin, origin + Vec3::ONE)),
        }
    }

    fn collision_boxes(&self, block: IVec3, visit: &mut dyn FnMut(Vec3, Vec3)) {
        let volumes = self
            .level
            .get_block(self.dimension, block.x, block.y, block.z, 0)
            .and_then(|id| self.blocks.get_components(id))
            .and_then(|components| components.get::<CollisionBoxesComponent>());
        match volumes {
            Some(volumes) => {
                let origin = block.as_vec3();
                for volume in volumes.volumes {
                    visit(origin + volume.origin, origin + volume.origin + volume.size);
                }
            }
            None => {
                if let Some((min, max)) = self.collision_box(block) {
                    visit(min, max);
                }
            }
        }
    }

    fn properties(&self, block: IVec3) -> BlockProperties {
        let Some(id) = self.level.get_block(self.dimension, block.x, block.y, block.z, 0) else {
            return BlockProperties::with_friction(FrictionComponent::DEFAULT);
        };
        let Some(components) = self.blocks.get_components(id) else {
            return BlockProperties::with_friction(FrictionComponent::DEFAULT);
        };
        let mut properties = BlockProperties::with_friction(components.get::<FrictionComponent>().map_or(FrictionComponent::DEFAULT, |friction| friction.friction));
        properties.climbable = components.get::<ClimbableComponent>().is_some_and(|climbable| climbable.climbable);
        properties.fluid = components.get::<FluidComponent>().and_then(|fluid| match fluid.liquid_type {
            liquid::WATER => Some(Fluid::Water),
            liquid::LAVA => Some(Fluid::Lava),
            _ => None,
        });
        if let Some(scale) = components.get::<VelocityScaleComponent>() {
            properties.velocity_scale = scale.scale;
        }
        if let Some(bounce) = components.get::<BounceComponent>() {
            properties.bounciness = bounce.bounciness;
        }
        properties
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unloaded_chunks_collide_but_heights_outside_the_world_do_not() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let level = crate::server_auth::block::tests::flat_level(&blocks);
        let world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: 0,
            air: blocks.get_block_id("minecraft:air"),
        };

        assert_eq!(world.collision_box(IVec3::new(40, 70, 4)), Some((Vec3::new(40.0, 70.0, 4.0), Vec3::new(41.0, 71.0, 5.0))));
        assert_eq!(world.collision_box(IVec3::new(4, 70, 4)), None);
        assert_eq!(world.collision_box(IVec3::new(4, 1000, 4)), None);
    }
}
