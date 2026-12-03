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
        condition: |it| (it["minecraft:cardinal_direction"] == "south" || it["minecraft:cardinal_direction"] == "north") && it["open_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.5, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "west" || it["minecraft:cardinal_direction"] == "east") && it["open_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 1.0))]
    }),
];
