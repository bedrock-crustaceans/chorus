use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static PRISMARINE: BlockDefinition = const_block! {
    identifier: block_id::PRISMARINE,
    states: [],
    components: [
        MapColorComponent { r: 76, g: 127, b: 153, a: 255 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
