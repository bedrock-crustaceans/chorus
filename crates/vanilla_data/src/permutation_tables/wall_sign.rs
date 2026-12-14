use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.28125, 0.0), Vec3::new(0.125, 0.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.28125, 0.0), Vec3::new(1.0, 0.5, 0.125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.28125, 0.875), Vec3::new(1.0, 0.5, 0.125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.875, 0.28125, 0.0), Vec3::new(0.125, 0.5, 1.0))]
    }),
];
