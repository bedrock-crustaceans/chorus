use crate::block_id;
use crate::permutation_tables;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::FACING_DIRECTION;

pub static END_ROD: BlockDefinition = const_block! {
    identifier: block_id::END_ROD,
    states: [FACING_DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        TransparentComponent { transparent: true },
        LightEmissionComponent { emission: 14 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER,
        SolidComponent { solid: false },
        SupportComponent::NONE,
    ],
    permutations: permutation_tables::rod::PERMUTATIONS,
};
