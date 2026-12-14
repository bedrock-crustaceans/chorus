use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2 || it["facing_direction"] == 3,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.375, 0.0), Vec3::new(0.25, 0.25, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4 || it["facing_direction"] == 5,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.375, 0.375), Vec3::new(1.0, 0.25, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 || it["facing_direction"] == 1,
        components: [SupportComponent::POST]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4 || it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.375, 0.375), Vec3::new(1.0, 0.25, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2 || it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.375, 0.0), Vec3::new(0.25, 0.25, 1.0))]
    }),
];
