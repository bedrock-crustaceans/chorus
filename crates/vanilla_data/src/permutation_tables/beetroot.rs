use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.171429, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.257143, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.342857, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.428571, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.514286, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 6,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.6, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 7,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.685714, 1.0))]
    }),
];
