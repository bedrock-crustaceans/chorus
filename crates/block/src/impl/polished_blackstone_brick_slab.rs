use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::MINECRAFT_VERTICAL_HALF;

pub static POLISHED_BLACKSTONE_BRICK_SLAB: BlockDefinition = const_block! {
    identifier: block_id::POLISHED_BLACKSTONE_BRICK_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(2.0),
    ],
    permutations: permutation_tables::slab::PERMUTATIONS,
};
