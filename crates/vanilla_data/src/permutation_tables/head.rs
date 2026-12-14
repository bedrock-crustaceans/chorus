use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.5), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [CollisionBoxComponent::new(Vec3::new(0.5, 0.25, 0.25), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.5), Vec3::new(0.5, 0.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.5, 0.25, 0.25), Vec3::new(0.5, 0.5, 0.5))]
    }),
];
