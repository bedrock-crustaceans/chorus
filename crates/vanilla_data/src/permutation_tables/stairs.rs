use crate::connection;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::support_component::{SupportComponent, SupportFace, SupportFaces};
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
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
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 0,
        components: [SupportComponent::new(SupportFaces::BOTTOM.with(BlockFace::East, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 1,
        components: [SupportComponent::new(SupportFaces::BOTTOM.with(BlockFace::West, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 2,
        components: [SupportComponent::new(SupportFaces::BOTTOM.with(BlockFace::South, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == false && it["weirdo_direction"] == 3,
        components: [SupportComponent::new(SupportFaces::BOTTOM.with(BlockFace::North, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 0,
        components: [SupportComponent::new(SupportFaces::TOP.with(BlockFace::East, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 1,
        components: [SupportComponent::new(SupportFaces::TOP.with(BlockFace::West, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 2,
        components: [SupportComponent::new(SupportFaces::TOP.with(BlockFace::South, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["upside_down_bit"] == true && it["weirdo_direction"] == 3,
        components: [SupportComponent::new(SupportFaces::TOP.with(BlockFace::North, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == false && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == true && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 1) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 1),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::West))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == false && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == true && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 2) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 2),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::South))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "inner_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "inner_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == false && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "none" && it["upside_down_bit"] == true && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == false && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "outer_left" && it["upside_down_bit"] == true && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == false && it["weirdo_direction"] == 3) || (it["minecraft:corner"] == "outer_right" && it["upside_down_bit"] == true && it["weirdo_direction"] == 3),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::North))]
    }),
];
