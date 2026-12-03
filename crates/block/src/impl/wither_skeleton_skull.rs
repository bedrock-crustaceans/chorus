use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::permutation_tables;
use crate::state::common::FACING_DIRECTION;
use crate::tick::vanilla::liquid;

pub static WITHER_SKELETON_SKULL: BlockDefinition = const_block! {
    identifier: block_id::WITHER_SKELETON_SKULL,
    states: [FACING_DIRECTION],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::BROKEN_BY_WATER,
    ],
    permutations: permutation_tables::head::PERMUTATIONS,
};
