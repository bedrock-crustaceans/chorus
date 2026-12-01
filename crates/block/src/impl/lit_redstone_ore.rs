use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::experience_drop_component::ExperienceDropComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::pick_item_component::PickItemComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static LIT_REDSTONE_ORE: BlockDefinition = const_block! {
    identifier: block_id::LIT_REDSTONE_ORE,
    states: [],
    components: [
        PickItemComponent { item: block_id::REDSTONE_ORE },
        ExperienceDropComponent { min: 1, max: 5 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightEmissionComponent { emission: 9 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
