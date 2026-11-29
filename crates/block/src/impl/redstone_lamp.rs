use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static REDSTONE_LAMP: BlockDefinition = const_block! {
    identifier: block_id::REDSTONE_LAMP,
    states: [],
    components: [
        RedstoneComponent::new(RedstoneDevice::Lamp { lit: false }),
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
    ],
    permutations: [],
};
