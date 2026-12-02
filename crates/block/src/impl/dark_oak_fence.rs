use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::flammable_component::FlammableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static DARK_OAK_FENCE: BlockDefinition = const_block! {
    identifier: block_id::DARK_OAK_FENCE,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25))]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
                CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            ])]
        },
    ],
};
