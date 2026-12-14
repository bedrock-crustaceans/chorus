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

pub static RAW_GOLD_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::RAW_GOLD_BLOCK,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 250, g: 238, b: 77, a: 255 },
        MineableComponent::hardness(5.0),
        TagsComponent::new(&[CowArc::Static("diamond_pick_diggable"), CowArc::Static("iron_pick_diggable"), CowArc::Static("minecraft:iron_tier_destructible"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
