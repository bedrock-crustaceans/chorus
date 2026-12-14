use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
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
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.125, 0.3125), Vec3::new(0.375, 0.5, 0.375))]
    }),
];
