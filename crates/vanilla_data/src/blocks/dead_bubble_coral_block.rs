use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static DEAD_BUBBLE_CORAL_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::DEAD_BUBBLE_CORAL_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 76, g: 76, b: 76, a: 255 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
