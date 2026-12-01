use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::experience_drop_component::ExperienceDropComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static COAL_ORE: BlockDefinition = const_block! {
    identifier: block_id::COAL_ORE,
    states: [],
    components: [
        ExperienceDropComponent { min: 0, max: 2 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
