use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 8,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0625, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 16,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.9375), Vec3::new(1.0, 1.0, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.9375, 0.0), Vec3::new(1.0, 0.0625, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["multi_face_direction_bits"] == 32,
        components: [SelectionBoxComponent::new(Vec3::new(0.9375, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
    }),
];
