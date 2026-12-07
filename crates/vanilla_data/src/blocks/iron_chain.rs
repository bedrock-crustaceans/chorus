use crate::block_id;
use crate::permutation_tables;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static IRON_CHAIN: BlockDefinition = const_block! {
    identifier: block_id::IRON_CHAIN,
    states: [PILLAR_AXIS],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        liquid::CONTAINS_WATER,
    ],
    permutations: permutation_tables::chain::PERMUTATIONS,
};
