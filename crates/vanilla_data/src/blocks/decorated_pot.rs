use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::DIRECTION;
use glam::Vec3;

pub static DECORATED_POT: BlockDefinition = const_block! {
    identifier: block_id::DECORATED_POT,
    states: [DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 142, g: 60, b: 46, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 1.0, 0.875)),
        liquid::CONTAINS_WATER,
        SupportComponent::POST,
        CubeShapedComponent,
    ],
    permutations: [],
};
