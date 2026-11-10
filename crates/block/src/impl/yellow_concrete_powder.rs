use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static YELLOW_CONCRETE_POWDER: BlockDefinition = const_block! {
    identifier: block_id::YELLOW_CONCRETE_POWDER,
    states: [],
    components: [
        BlockMechanicComponent::new(BlockMechanic::Falling),
        MapColorComponent { r: 229, g: 229, b: 51, a: 255 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
