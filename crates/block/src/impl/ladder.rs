use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::climbable_component::ClimbableComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::FACING_DIRECTION;
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static LADDER: BlockDefinition = const_block! {
    identifier: block_id::LADDER,
    states: [FACING_DIRECTION],
    components: [
        ClimbableComponent { climbable: true },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.4),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 1.0, 0.0)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["facing_direction"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8125), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4,
            components: [CollisionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
    ],
};
