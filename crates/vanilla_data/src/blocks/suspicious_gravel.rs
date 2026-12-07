use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::{BRUSHED_PROGRESS, HANGING};

pub static SUSPICIOUS_GRAVEL: BlockDefinition = const_block! {
    identifier: block_id::SUSPICIOUS_GRAVEL,
    states: [BRUSHED_PROGRESS, HANGING],
    components: [
        ExplosionResistanceComponent { resistance: 0.25 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(0.25),
        SupportComponent::ALL,
    ],
    permutations: [],
};
