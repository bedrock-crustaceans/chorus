use crate::block_id;
use crate::tick;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::drying_component::{DryingComponent, Wetness};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static BUBBLE_CORAL_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::BUBBLE_CORAL_BLOCK,
    states: [],
    components: [
        DryingComponent::into_block(Wetness::TouchingOrBuried, block_id::DEAD_BUBBLE_CORAL_BLOCK),
        tick::CORAL_BLOCK_UPDATE,
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        MineableComponent::hardness(1.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
