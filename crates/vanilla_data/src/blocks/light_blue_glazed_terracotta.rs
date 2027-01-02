use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::FACING_DIRECTION;

pub static LIGHT_BLUE_GLAZED_TERRACOTTA: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_BLUE_GLAZED_TERRACOTTA,
    states: [FACING_DIRECTION],
    components: [
        placement::GLAZED_TERRACOTTA,
        ExplosionResistanceComponent { resistance: 1.4 },
        MapColorComponent { r: 102, g: 153, b: 216, a: 255 },
        MineableComponent::hardness(1.4),
        MoveableComponent { movement: Movement::Both, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
