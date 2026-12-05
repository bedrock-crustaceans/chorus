use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static STONECUTTER: BlockDefinition = const_block! {
    identifier: block_id::STONECUTTER,
    states: [],
    components: [
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
