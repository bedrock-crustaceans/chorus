use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static RESIN_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::RESIN_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        MapColorComponent { r: 159, g: 82, b: 36, a: 255 },
        MineableComponent::hardness(0.0),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
