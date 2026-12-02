use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{WALL_CONNECTION_TYPE_EAST, WALL_CONNECTION_TYPE_NORTH, WALL_CONNECTION_TYPE_SOUTH, WALL_CONNECTION_TYPE_WEST, WALL_POST_BIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static POLISHED_DEEPSLATE_WALL: BlockDefinition = const_block! {
    identifier: block_id::POLISHED_DEEPSLATE_WALL,
    states: [WALL_CONNECTION_TYPE_EAST, WALL_CONNECTION_TYPE_NORTH, WALL_CONNECTION_TYPE_SOUTH, WALL_CONNECTION_TYPE_WEST, WALL_POST_BIT],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.5),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.5, 1.0)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.75, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none" && it["wall_post_bit"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.0), Vec3::new(0.375, 1.5, 1.0))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none" && it["wall_post_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 1.5, 1.0))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.75, 1.5, 1.0))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none" && it["wall_post_bit"] == false,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.3125), Vec3::new(1.0, 1.5, 0.375))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none" && it["wall_post_bit"] == true,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 1.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.75, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.75, 1.5, 1.0))]
        },
    ],
};
