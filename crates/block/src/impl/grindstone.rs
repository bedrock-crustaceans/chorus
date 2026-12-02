use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{ATTACHMENT, DIRECTION};
use crate::tick::vanilla::liquid;

pub static GRINDSTONE: BlockDefinition = const_block! {
    identifier: block_id::GRINDSTONE,
    states: [ATTACHMENT, DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.0),
        CollisionShapeComponent::new(shape::grindstone),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
