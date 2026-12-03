use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::{MINECRAFT_CORNER, UPSIDE_DOWN_BIT, WEIRDO_DIRECTION};
use crate::tick::vanilla::liquid;

pub static WAXED_OXIDIZED_CUT_COPPER_STAIRS: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_CUT_COPPER_STAIRS,
    states: [UPSIDE_DOWN_BIT, WEIRDO_DIRECTION, MINECRAFT_CORNER],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 22, g: 126, b: 134, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(3.0),
        liquid::CONTAINS_WATER,
    ],
    permutations: permutation_tables::stairs::PERMUTATIONS,
};
