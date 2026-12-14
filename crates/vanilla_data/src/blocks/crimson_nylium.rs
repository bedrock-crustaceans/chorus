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

pub static CRIMSON_NYLIUM: BlockDefinition = const_block! {
    identifier: block_id::CRIMSON_NYLIUM,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.4 },
        MapColorComponent { r: 189, g: 48, b: 49, a: 255 },
        MineableComponent::hardness(0.4),
        TagsComponent::new(&[CowArc::Static("fertilize_area"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
