use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::MINECRAFT_VERTICAL_HALF;

pub static MAGENTA_CONCRETE_SLAB: BlockDefinition = const_block! {
    identifier: block_id::MAGENTA_CONCRETE_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 178, g: 76, b: 216, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(1.8),
    ],
    permutations: permutation_tables::slab::PERMUTATIONS,
};
