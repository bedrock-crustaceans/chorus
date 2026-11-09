use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static LIGHT_GRAY_TERRACOTTA: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_GRAY_TERRACOTTA,
    states: [],
    components: [
        SupportComponent::ALL,
        MapColorComponent { r: 135, g: 107, b: 98, a: 255 },
        MineableComponent::hardness(1.25),
    ],
    permutations: [],
};
