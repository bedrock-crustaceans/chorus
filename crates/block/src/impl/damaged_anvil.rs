use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;
use crate::tick::vanilla::liquid;

pub static DAMAGED_ANVIL: BlockDefinition = const_block! {
    identifier: block_id::DAMAGED_ANVIL,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        liquid::CONTAINS_WATER,
    ],
    permutations: permutation_tables::anvil::PERMUTATIONS,
};
