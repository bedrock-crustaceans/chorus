use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static SMOOTH_QUARTZ: BlockDefinition = const_block! {
    identifier: block_id::SMOOTH_QUARTZ,
    states: [PILLAR_AXIS],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        MineableComponent::hardness(0.8),
        SupportComponent::ALL,
    ],
    permutations: [],
};
