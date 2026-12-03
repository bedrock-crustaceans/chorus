use crate::block_definition::BlockPermutationDefinition;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::const_permutation;
use atomicow::CowArc;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::enabled(false)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 0 || it["facing_direction"] == 1 || it["facing_direction"] == 4 || it["facing_direction"] == 5) && it["hanging"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.875, 0.0), Vec3::new(0.25, 0.125, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 2 || it["facing_direction"] == 3) && it["hanging"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.875, 0.375), Vec3::new(1.0, 0.125, 0.25))]
    }),
];
