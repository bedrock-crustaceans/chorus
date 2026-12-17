use crate::block_id;
use crate::signal;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::signal_component::SignalComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::state::common::{LIT, POWERED_BIT};
use chorus_block::{const_block, const_permutation};

pub static WAXED_WEATHERED_COPPER_BULB: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_COPPER_BULB,
    states: [LIT, POWERED_BIT],
    components: [
        ExplosionResistanceComponent { resistance: 6.0 },
        SignalComponent::DEVICE,
        signal::reaction::COPPER_BULB,
        MapColorComponent { r: 58, g: 142, b: 140, a: 255 },
        LightEmissionComponent { emission: 8 },
        MineableComponent::hardness(3.0),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("minecraft:stone_tier_destructible"), CowArc::Static("stone_pick_diggable")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["lit"] == false,
            components: [LightEmissionComponent { emission: 0 }]
        },
    ],
};
