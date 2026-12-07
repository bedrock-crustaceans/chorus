use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static LAPIS_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::LAPIS_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 74, g: 128, b: 255, a: 255 },
        MineableComponent::hardness(3.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
