use crate::block_id;
use crate::support_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::friction_component::FrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::AGE_4;

pub static FROSTED_ICE: BlockDefinition = const_block! {
    identifier: block_id::FROSTED_ICE,
    states: [AGE_4],
    components: [
        TransparentComponent { transparent: true },
        RedstoneConductivityComponent { conductor: false },
        ExplosionResistanceComponent { resistance: 0.5 },
        MapColorComponent { r: 160, g: 160, b: 255, a: 255 },
        FrictionComponent { friction: 0.98 },
        LightDampeningComponent { dampening: 2 },
        MineableComponent::hardness(0.5),
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_SETTLE_AND_BUILDABLE),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
