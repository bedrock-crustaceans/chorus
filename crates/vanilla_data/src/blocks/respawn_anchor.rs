use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::state::common::RESPAWN_ANCHOR_CHARGE;
use chorus_block::{const_block, const_permutation};

pub static RESPAWN_ANCHOR: BlockDefinition = const_block! {
    identifier: block_id::RESPAWN_ANCHOR,
    states: [RESPAWN_ANCHOR_CHARGE],
    components: [
        ExplosionResistanceComponent { resistance: 1200.0 },
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        MineableComponent::hardness(50.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:diamond_tier_destructible"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["respawn_anchor_charge"] == 1,
            components: [LightEmissionComponent { emission: 3 }]
        },
        const_permutation! {
            condition: |it| it["respawn_anchor_charge"] == 2,
            components: [LightEmissionComponent { emission: 7 }]
        },
        const_permutation! {
            condition: |it| it["respawn_anchor_charge"] == 3,
            components: [LightEmissionComponent { emission: 11 }]
        },
        const_permutation! {
            condition: |it| it["respawn_anchor_charge"] == 4,
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
