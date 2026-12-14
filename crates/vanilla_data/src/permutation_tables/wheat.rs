use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.285714, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.428571, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.571429, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.714286, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.857143, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 6,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 7,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.142857, 1.0))]
    }),
];
