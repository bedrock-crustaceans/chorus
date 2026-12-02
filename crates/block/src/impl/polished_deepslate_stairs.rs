use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{MINECRAFT_CORNER, UPSIDE_DOWN_BIT, WEIRDO_DIRECTION};
use crate::tick::vanilla::liquid;

pub static POLISHED_DEEPSLATE_STAIRS: BlockDefinition = const_block! {
    identifier: block_id::POLISHED_DEEPSLATE_STAIRS,
    states: [UPSIDE_DOWN_BIT, WEIRDO_DIRECTION, MINECRAFT_CORNER],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(3.5),
        CollisionShapeComponent::new(shape::stairs),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
