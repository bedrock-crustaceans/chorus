use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::{FallingTick, TickComponent};

pub static PURPLE_CONCRETE_POWDER: BlockDefinition = const_block! {
    identifier: block_id::PURPLE_CONCRETE_POWDER,
    states: [],
    components: [
        BlockMechanicComponent::new(BlockMechanic::Falling),
        TickComponent::new(2, &FallingTick),
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
