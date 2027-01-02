use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static STRIPPED_WARPED_STEM: BlockDefinition = const_block! {
    identifier: block_id::STRIPPED_WARPED_STEM,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        ExplosionResistanceComponent { resistance: 2.0 },
        MapColorComponent { r: 58, g: 142, b: 140, a: 255 },
        MineableComponent::hardness(2.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
