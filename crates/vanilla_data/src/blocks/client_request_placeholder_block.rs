use crate::support_kind;
use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::const_block;

pub static CLIENT_REQUEST_PLACEHOLDER_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::CLIENT_REQUEST_PLACEHOLDER_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 3600000.0 },
        SolidComponent { solid: false },
        SupportComponent::new(SupportFaces::ALL, &[], support_kind::ONLY_CLING),
        CubeShapedComponent,
    ],
    permutations: [],
};
