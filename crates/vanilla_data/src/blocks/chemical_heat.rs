use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static CHEMICAL_HEAT: BlockDefinition = const_block! {
    identifier: block_id::CHEMICAL_HEAT,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 2.5 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
