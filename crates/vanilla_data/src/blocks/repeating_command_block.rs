use crate::block_id;
use crate::placement;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::{CONDITIONAL_BIT, FACING_DIRECTION};

pub static REPEATING_COMMAND_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::REPEATING_COMMAND_BLOCK,
    states: [CONDITIONAL_BIT, FACING_DIRECTION],
    components: [
        placement::LAUNCHER,
        BlockEntityComponent::movable("CommandBlock"),
        ExplosionResistanceComponent { resistance: 3600000.0 },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
