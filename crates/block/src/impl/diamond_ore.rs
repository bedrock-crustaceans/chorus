use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::experience_drop_component::ExperienceDropComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static DIAMOND_ORE: BlockDefinition = const_block! {
    identifier: block_id::DIAMOND_ORE,
    states: [],
    components: [
        ExperienceDropComponent { min: 3, max: 7 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
