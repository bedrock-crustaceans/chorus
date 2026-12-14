use crate::block_id;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::friction_component::FrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::AGE_4;

pub static BRITTLE_ICE: BlockDefinition = const_block! {
    identifier: block_id::BRITTLE_ICE,
    states: [AGE_4],
    components: [
        TransparentComponent { transparent: true },
        RedstoneConductivityComponent { conductor: false },
        MapColorComponent { r: 160, g: 160, b: 255, a: 255 },
        FrictionComponent { friction: 0.98 },
        LightDampeningComponent { dampening: 2 },
        MineableComponent::hardness(0.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_BUILDABLE),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
