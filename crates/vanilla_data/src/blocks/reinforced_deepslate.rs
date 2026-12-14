use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static REINFORCED_DEEPSLATE: BlockDefinition = const_block! {
    identifier: block_id::REINFORCED_DEEPSLATE,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 1200.0 },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
