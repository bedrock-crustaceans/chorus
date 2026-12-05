use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static CHISELED_TUFF_BRICKS: BlockDefinition = const_block! {
    identifier: block_id::CHISELED_TUFF_BRICKS,
    states: [],
    components: [
        MapColorComponent { r: 57, g: 41, b: 35, a: 255 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
