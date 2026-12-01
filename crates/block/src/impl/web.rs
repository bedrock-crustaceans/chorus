use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::component::velocity_scale_component::VelocityScaleComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static WEB: BlockDefinition = const_block! {
    identifier: block_id::WEB,
    states: [],
    components: [
        FallDamageComponent { multiplier: 0.0 },
        VelocityScaleComponent { scale: Vec3::new(0.25, 0.05, 0.25) },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 199, g: 199, b: 199, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(4.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
