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
use chorus_block::state::common::MINECRAFT_VERTICAL_HALF;

pub static POLISHED_BLACKSTONE_BRICK_DOUBLE_SLAB: BlockDefinition = const_block! {
    identifier: block_id::POLISHED_BLACKSTONE_BRICK_DOUBLE_SLAB,
    states: [MINECRAFT_VERTICAL_HALF],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        MineableComponent::hardness(2.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
