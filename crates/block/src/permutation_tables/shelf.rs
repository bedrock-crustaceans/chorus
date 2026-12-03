use crate::block_definition::BlockPermutationDefinition;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::const_permutation;
use atomicow::CowArc;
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
];
