use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static UNKNOWN: BlockDefinition = const_block! {
    identifier: block_id::UNKNOWN,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
