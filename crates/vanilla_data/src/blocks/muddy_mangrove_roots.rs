use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::PILLAR_AXIS;

pub static MUDDY_MANGROVE_ROOTS: BlockDefinition = const_block! {
    identifier: block_id::MUDDY_MANGROVE_ROOTS,
    states: [PILLAR_AXIS],
    components: [
        ExplosionResistanceComponent { resistance: 0.7 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 129, g: 86, b: 49, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.7),
        TagsComponent::new(&[CowArc::Static("dirt"), CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
