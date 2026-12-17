use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static NETHERREACTOR: BlockDefinition = const_block! {
    identifier: block_id::NETHERREACTOR,
    states: [],
    components: [
        BlockEntityComponent::movable("NetherReactor"),
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
