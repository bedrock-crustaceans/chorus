use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static REDSTONE_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::REDSTONE_BLOCK,
    states: [],
    components: [
        RedstoneComponent::new(RedstoneDevice::Block),
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        MineableComponent::hardness(5.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
