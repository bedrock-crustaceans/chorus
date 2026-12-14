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

pub static PALE_MOSS_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::PALE_MOSS_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.1 },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        MineableComponent::hardness(0.1),
        TagsComponent::new(&[CowArc::Static("dirt"), CowArc::Static("fertilize_area"), CowArc::Static("minecraft:is_hoe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
