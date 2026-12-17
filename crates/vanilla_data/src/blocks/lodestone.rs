use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static LODESTONE: BlockDefinition = const_block! {
    identifier: block_id::LODESTONE,
    states: [],
    components: [
        BlockEntityComponent::movable("Lodestone"),
        ExplosionResistanceComponent { resistance: 3.5 },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        MineableComponent::hardness(2.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
