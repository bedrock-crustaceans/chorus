use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static CALCITE_PILLAR: BlockDefinition = const_block! {
    identifier: block_id::CALCITE_PILLAR,
    states: [PILLAR_AXIS],
    components: [
        placement::PILLAR,
        MapColorComponent { r: 209, g: 177, b: 161, a: 255 },
        MineableComponent::hardness(0.75),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
