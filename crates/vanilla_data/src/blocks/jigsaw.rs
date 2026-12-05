use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::const_block;
use chorus_block::state::common::{FACING_DIRECTION, ROTATION};

pub static JIGSAW: BlockDefinition = const_block! {
    identifier: block_id::JIGSAW,
    states: [FACING_DIRECTION, ROTATION],
    components: [
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
    ],
    permutations: [],
};
