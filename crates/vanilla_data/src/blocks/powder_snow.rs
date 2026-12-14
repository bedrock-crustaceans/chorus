use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bucket_component::BucketComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fall_damage_component::FallDamageComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::velocity_scale_component::VelocityScaleComponent;
use chorus_block::const_block;
use glam::Vec3;

pub static POWDER_SNOW: BlockDefinition = const_block! {
    identifier: block_id::POWDER_SNOW,
    states: [],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.25 },
        VelocityScaleComponent { scale: Vec3::new(0.9, 1.5, 0.9) },
        MovementComponent { climbable_with_powder_snow_gear: true, ..MovementComponent::DEFAULT },
        FallDamageComponent { multiplier: 0.0 },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.25),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        BucketComponent::new("minecraft:bucket", "minecraft:powder_snow_bucket", "bucket.fill_powder_snow", "bucket.empty_powder_snow", false, false),
        CollisionBoxComponent::Disabled,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
