use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::HANGING;
use crate::tick::vanilla::liquid;

pub static SOUL_LANTERN: BlockDefinition = const_block! {
    identifier: block_id::SOUL_LANTERN,
    states: [HANGING],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightEmissionComponent { emission: 10 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionShapeComponent::new(shape::lantern),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
