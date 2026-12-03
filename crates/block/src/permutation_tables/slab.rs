use crate::block_definition::BlockPermutationDefinition;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::const_permutation;
use atomicow::CowArc;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:vertical_half"] == "top",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0))]
    }),
];
