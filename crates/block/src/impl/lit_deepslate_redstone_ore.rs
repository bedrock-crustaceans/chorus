use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::experience_drop_component::ExperienceDropComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::pick_item_component::PickItemComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static LIT_DEEPSLATE_REDSTONE_ORE: BlockDefinition = const_block! {
    identifier: block_id::LIT_DEEPSLATE_REDSTONE_ORE,
    states: [],
    components: [
        PickItemComponent { item: block_id::DEEPSLATE_REDSTONE_ORE },
        ExperienceDropComponent { min: 1, max: 5 },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        LightEmissionComponent { emission: 9 },
        MineableComponent::hardness(4.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
