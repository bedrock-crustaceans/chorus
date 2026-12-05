use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_right"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_left"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_right"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == false && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_left"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_right"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 0 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_left"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_left") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "outer_right"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["upside_down_bit"] == true && it["weirdo_direction"] == 1 && it["minecraft:corner"] == "outer_right") || (it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "outer_left"),
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "none",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_left",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3 && it["minecraft:corner"] == "inner_right",
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 0.5)),
            CollisionVolume::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.5, 0.5, 0.5)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true,
        components: [SupportComponent::TOP]
    }),
];
