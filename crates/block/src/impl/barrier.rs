use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static BARRIER: BlockDefinition = const_block! {
    identifier: block_id::BARRIER,
    states: [],
    components: [
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
    ],
    permutations: [],
};
