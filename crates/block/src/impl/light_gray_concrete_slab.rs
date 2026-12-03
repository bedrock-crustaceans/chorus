use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::MINECRAFT_VERTICAL_HALF;

pub static LIGHT_GRAY_CONCRETE_SLAB: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_GRAY_CONCRETE_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(1.8),
    ],
    permutations: permutation_tables::slab::PERMUTATIONS,
};
