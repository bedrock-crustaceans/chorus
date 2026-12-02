use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static GLASS_PANE: BlockDefinition = const_block! {
    identifier: block_id::GLASS_PANE,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.4375), Vec3::new(0.125, 1.0, 0.125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.5), Vec3::new(0.125, 1.0, 0.5))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.5), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 0.5))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.5, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(1.0, 1.0, 0.125))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.5), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(1.0, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.5), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(1.0, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.4375), Vec3::new(0.5, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.4375), Vec3::new(1.0, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.4375, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            ])]
        },
    ],
};
