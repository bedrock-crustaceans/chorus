use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static SHROOMLIGHT: BlockDefinition = const_block! {
    identifier: block_id::SHROOMLIGHT,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 1.0 },
        MapColorComponent { r: 153, g: 51, b: 51, a: 255 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(1.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_hoe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
