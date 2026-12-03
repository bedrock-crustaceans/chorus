use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::LIT;

pub static CANDLE_CAKE: BlockDefinition = const_block! {
    identifier: block_id::CANDLE_CAKE,
    states: [LIT],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
    ],
    permutations: permutation_tables::candle_cake::PERMUTATIONS,
};
