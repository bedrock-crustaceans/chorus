use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "west",
        components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "north",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.6875), Vec3::new(1.0, 1.0, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::West, SupportFace::All), &[], support_kind::ONLY_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "north",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::South, SupportFace::All), &[], support_kind::ONLY_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "west",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::East, SupportFace::All), &[], support_kind::ONLY_CLING)]
    }),
];
