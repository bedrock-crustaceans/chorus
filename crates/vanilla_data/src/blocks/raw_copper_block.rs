use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static RAW_COPPER_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::RAW_COPPER_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        MineableComponent::hardness(5.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
