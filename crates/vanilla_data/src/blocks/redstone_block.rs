use crate::block_id;
use crate::signal;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static REDSTONE_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::REDSTONE_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        signal::REDSTONE_BLOCK,
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        MineableComponent::hardness(5.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
