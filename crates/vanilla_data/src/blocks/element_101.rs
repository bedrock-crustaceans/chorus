use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static ELEMENT_101: BlockDefinition = const_block! {
    identifier: block_id::ELEMENT_101,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.3),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
