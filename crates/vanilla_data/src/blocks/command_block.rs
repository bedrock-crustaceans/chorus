use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::{CONDITIONAL_BIT, FACING_DIRECTION};

pub static COMMAND_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::COMMAND_BLOCK,
    states: [CONDITIONAL_BIT, FACING_DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 3600000.0 },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
