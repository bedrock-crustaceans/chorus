use crate::block_id;
use crate::placement;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static PEARLESCENT_FROGLIGHT: BlockDefinition = const_block! {
    identifier: block_id::PEARLESCENT_FROGLIGHT,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        ExplosionResistanceComponent { resistance: 0.3 },
        MapColorComponent { r: 242, g: 127, b: 165, a: 255 },
        LightEmissionComponent { emission: 15 },
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
