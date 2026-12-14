use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static POLISHED_DIORITE: BlockDefinition = const_block! {
    identifier: block_id::POLISHED_DIORITE,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        MineableComponent::hardness(1.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("stone")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
