use crate::block_id;
use crate::permutation_tables;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::const_block;
use chorus_block::state::common::{DRIPSTONE_THICKNESS, HANGING};

pub static SULFUR_SPIKE: BlockDefinition = const_block! {
    identifier: block_id::SULFUR_SPIKE,
    states: [DRIPSTONE_THICKNESS, HANGING],
    components: [
        ExplosionResistanceComponent { resistance: 3.0 },
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
    ],
    permutations: permutation_tables::dripstone_spike::PERMUTATIONS,
};
