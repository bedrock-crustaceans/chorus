use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::LIT;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static CANDLE_CAKE: BlockDefinition = const_block! {
    identifier: block_id::CANDLE_CAKE,
    states: [LIT],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.0625), Vec3::new(0.75, 0.5, 0.875)),
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.0625), Vec3::new(0.75, 0.5, 0.875)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["lit"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["lit"] == true,
            components: [LightEmissionComponent { emission: 3 }]
        },
    ],
};
