use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::climbable_component::ClimbableComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::TWISTING_VINES_AGE;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static TWISTING_VINES: BlockDefinition = const_block! {
    identifier: block_id::TWISTING_VINES,
    states: [TWISTING_VINES_AGE],
    components: [
        ClimbableComponent { climbable: true },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 76, g: 127, b: 153, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent { origin: Vec3::new(0.25, 0.0, 0.25), size: Vec3::new(0.5, 0.9375, 0.5), enabled: false },
        liquid::BROKEN_BY_WATER,
    ],
    permutations: [],
};
