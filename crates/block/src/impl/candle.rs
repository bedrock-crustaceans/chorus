use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{CANDLES, LIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static CANDLE: BlockDefinition = const_block! {
    identifier: block_id::CANDLE,
    states: [CANDLES, LIT],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.4375), Vec3::new(0.125, 0.375, 0.125)),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.1),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["lit"] == true && it["candles"] == 0,
            components: [LightEmissionComponent { emission: 3 }]
        },
        const_permutation! {
            condition: |it| it["lit"] == true && it["candles"] == 1,
            components: [LightEmissionComponent { emission: 6 }]
        },
        const_permutation! {
            condition: |it| it["lit"] == true && it["candles"] == 2,
            components: [LightEmissionComponent { emission: 9 }]
        },
        const_permutation! {
            condition: |it| it["lit"] == true && it["candles"] == 3,
            components: [LightEmissionComponent { emission: 12 }]
        },
        const_permutation! {
            condition: |it| it["candles"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.4375), Vec3::new(0.375, 0.375, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["candles"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.375), Vec3::new(0.3125, 0.375, 0.3125))]
        },
        const_permutation! {
            condition: |it| it["candles"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.375, 0.3125))]
        },
    ],
};
