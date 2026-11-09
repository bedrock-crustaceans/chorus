use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::loot_component::LootComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::state::common::PILLAR_AXIS;

pub static DEEPSLATE: BlockDefinition = const_block! {
    identifier: block_id::DEEPSLATE,
    states: [PILLAR_AXIS],
    components: [
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
        LootComponent::item(block_id::COBBLED_DEEPSLATE),
    ],
    permutations: [],
};
