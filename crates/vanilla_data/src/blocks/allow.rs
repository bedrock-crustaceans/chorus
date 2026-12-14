use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static ALLOW: BlockDefinition = const_block! {
    identifier: block_id::ALLOW,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 3600.0 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
