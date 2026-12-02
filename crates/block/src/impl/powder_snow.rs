use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::movement_component::MovementComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::component::velocity_scale_component::VelocityScaleComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static POWDER_SNOW: BlockDefinition = const_block! {
    identifier: block_id::POWDER_SNOW,
    states: [],
    components: [
        VelocityScaleComponent { scale: Vec3::new(0.9, 1.5, 0.9) },
        MovementComponent { climbable_with_powder_snow_gear: true, ..MovementComponent::DEFAULT },
        FallDamageComponent { multiplier: 0.0 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.25),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::enabled(false),
    ],
    permutations: [],
};
