use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static MAGENTA_CONCRETE_POWDER: BlockDefinition = const_block! {
    identifier: block_id::MAGENTA_CONCRETE_POWDER,
    states: [],
    components: [
        BlockMechanicComponent::new(BlockMechanic::Falling),
        MapColorComponent { r: 178, g: 76, b: 216, a: 255 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
