use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::state::common::{LIT, POWERED_BIT};
use crate::{const_block, const_permutation};

pub static WAXED_WEATHERED_COPPER_BULB: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_COPPER_BULB,
    states: [LIT, POWERED_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::CopperBulb),
        MapColorComponent { r: 58, g: 142, b: 140, a: 255 },
        LightEmissionComponent { emission: 8 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["lit"] == false,
            components: [LightEmissionComponent { emission: 0 }]
        },
    ],
};
