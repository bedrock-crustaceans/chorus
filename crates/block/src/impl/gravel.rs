use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static GRAVEL: BlockDefinition = const_block! {
    identifier: block_id::GRAVEL,
    states: [],
    components: [
        BlockMechanicComponent::new(BlockMechanic::Falling),
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(0.6),
        SupportComponent::ALL,
    ],
    permutations: [],
};
