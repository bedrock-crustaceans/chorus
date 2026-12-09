use crate::block_id;
use crate::shape;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static BARRIER: BlockDefinition = const_block! {
    identifier: block_id::BARRIER,
    states: [],
    components: [
        shape::NEVER_JOINED,
        ExplosionResistanceComponent { resistance: 3600000.8 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
