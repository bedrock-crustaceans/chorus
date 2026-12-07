use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static INVISIBLE_BEDROCK: BlockDefinition = const_block! {
    identifier: block_id::INVISIBLE_BEDROCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 3600000.0 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
