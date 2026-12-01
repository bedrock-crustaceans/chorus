use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::pick_item_component::PickItemComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static LIT_REDSTONE_LAMP: BlockDefinition = const_block! {
    identifier: block_id::LIT_REDSTONE_LAMP,
    states: [],
    components: [
        PickItemComponent { item: block_id::REDSTONE_LAMP },
        RedstoneComponent::new(RedstoneDevice::Lamp { lit: true }),
        LightEmissionComponent { emission: 15 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
    ],
    permutations: [],
};
