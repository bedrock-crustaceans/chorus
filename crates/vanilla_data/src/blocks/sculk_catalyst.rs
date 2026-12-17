use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::BLOOM;

pub static SCULK_CATALYST: BlockDefinition = const_block! {
    identifier: block_id::SCULK_CATALYST,
    states: [BLOOM],
    components: [
        BlockEntityComponent::movable("SculkCatalyst"),
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 13, g: 18, b: 23, a: 255 },
        LightEmissionComponent { emission: 6 },
        MineableComponent::hardness(3.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_hoe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
