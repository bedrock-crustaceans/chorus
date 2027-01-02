use crate::block_id;
use crate::placement;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::DIRECTION;

pub static ELEMENT_CONSTRUCTOR: BlockDefinition = const_block! {
    identifier: block_id::ELEMENT_CONSTRUCTOR,
    states: [DIRECTION],
    components: [
        placement::CHEMISTRY_TABLE,
        TransparentComponent { transparent: true },
        ExplosionResistanceComponent { resistance: 2.5 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        liquid::BROKEN_BY_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
