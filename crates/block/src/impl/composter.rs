use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::COMPOSTER_FILL_LEVEL;
use crate::tick::vanilla::liquid;

pub static COMPOSTER: BlockDefinition = const_block! {
    identifier: block_id::COMPOSTER,
    states: [COMPOSTER_FILL_LEVEL],
    components: [
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(0.6),
        CollisionShapeComponent::new(shape::composter),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
