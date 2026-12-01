use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::experience_drop_component::ExperienceDropComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static DEEPSLATE_REDSTONE_ORE: BlockDefinition = const_block! {
    identifier: block_id::DEEPSLATE_REDSTONE_ORE,
    states: [],
    components: [
        ExperienceDropComponent { min: 1, max: 5 },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        MineableComponent::hardness(4.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
