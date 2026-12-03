use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::MINECRAFT_VERTICAL_HALF;

pub static WAXED_WEATHERED_CUT_COPPER_SLAB: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_CUT_COPPER_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 58, g: 142, b: 140, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(3.0),
    ],
    permutations: permutation_tables::slab::PERMUTATIONS,
};
