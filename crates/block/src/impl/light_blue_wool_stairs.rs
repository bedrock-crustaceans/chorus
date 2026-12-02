use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::flammable_component::FlammableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::state::common::{MINECRAFT_CORNER, UPSIDE_DOWN_BIT, WEIRDO_DIRECTION};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static LIGHT_BLUE_WOOL_STAIRS: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_BLUE_WOOL_STAIRS,
    states: [UPSIDE_DOWN_BIT, WEIRDO_DIRECTION, MINECRAFT_CORNER],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 102, g: 153, b: 216, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.8),
        CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ]),
        liquid::CONTAINS_WATER,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_left"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_right"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_left"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_right"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_left"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_right"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_left"),
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "none",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_left",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
        const_permutation! {
            condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_right",
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
                CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
            ])]
        },
    ],
};
