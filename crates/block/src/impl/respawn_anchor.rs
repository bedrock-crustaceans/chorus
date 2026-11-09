use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::support_component::SupportComponent;
use crate::state::common::RESPAWN_ANCHOR_CHARGE;
use crate::{const_block, const_permutation};

pub static RESPAWN_ANCHOR: BlockDefinition = const_block! {
    identifier: block_id::RESPAWN_ANCHOR,
    states: [RESPAWN_ANCHOR_CHARGE],
    components: [
        MapColorComponent { r: 25, g: 25, b: 25, a: 255 },
        MineableComponent::hardness(50.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        SupportComponent::ALL,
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
