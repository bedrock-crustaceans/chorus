use crate::block_definition::BlockPermutationDefinition;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::const_permutation;
use atomicow::CowArc;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.5, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.125, 0.3125), Vec3::new(0.375, 0.5, 0.375))]
    }),
];
