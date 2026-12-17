use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::POTENT_SULFUR_STATE;

pub static POTENT_SULFUR: BlockDefinition = const_block! {
    identifier: block_id::POTENT_SULFUR,
    states: [POTENT_SULFUR_STATE],
    components: [
        BlockEntityComponent::movable("PotentSulfurBlock"),
        ExplosionResistanceComponent { resistance: 6.0 },
        MapColorComponent { r: 250, g: 238, b: 77, a: 255 },
        MineableComponent::hardness(1.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
