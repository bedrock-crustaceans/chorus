use crate::block_id;
use crate::permutation_tables;
use crate::signal;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::FACING_DIRECTION;

pub static STICKY_PISTON_ARM_COLLISION: BlockDefinition = const_block! {
    identifier: block_id::STICKY_PISTON_ARM_COLLISION,
    states: [FACING_DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 1.5 },
        signal::STICKY_PISTON_ARM,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
    ],
    permutations: permutation_tables::piston_arm::PERMUTATIONS,
};
