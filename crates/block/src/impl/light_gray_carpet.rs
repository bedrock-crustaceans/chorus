use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::movement_component::MovementComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static LIGHT_GRAY_CARPET: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_GRAY_CARPET,
    states: [],
    components: [
        MovementComponent { jump_check_below: true, ..MovementComponent::DEFAULT },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
        liquid::CONTAINS_AND_BROKEN_BY_WATER,
    ],
    permutations: [],
};
