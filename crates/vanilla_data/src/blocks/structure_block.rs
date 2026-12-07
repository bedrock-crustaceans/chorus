use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::STRUCTURE_BLOCK_TYPE;

pub static STRUCTURE_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::STRUCTURE_BLOCK,
    states: [STRUCTURE_BLOCK_TYPE],
    components: [
        ExplosionResistanceComponent { resistance: 3600000.0 },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::TOP,
    ],
    permutations: [],
};
