use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::FACING_DIRECTION;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static STICKY_PISTON_ARM_COLLISION: BlockDefinition = const_block! {
    identifier: block_id::STICKY_PISTON_ARM_COLLISION,
    states: [FACING_DIRECTION],
    components: [
        RedstoneComponent::new(RedstoneDevice::PistonArm { sticky: true }),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["facing_direction"] == 0,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.75, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 1,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.75, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 2,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.75), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.0), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 3,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.75), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.75, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.0, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 5,
            components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.75, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
        },
    ],
};
