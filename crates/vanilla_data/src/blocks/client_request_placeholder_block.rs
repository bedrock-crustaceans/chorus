use crate::block_id;
use crate::support_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::const_block;

pub static CLIENT_REQUEST_PLACEHOLDER_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::CLIENT_REQUEST_PLACEHOLDER_BLOCK,
    states: [],
    components: [
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 3600000.0 },
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_CLING),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
