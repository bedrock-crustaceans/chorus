use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true && it["propagule_stage"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.191667, 0.1875, 0.258333), Vec3::new(0.25, 0.8125, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true && it["propagule_stage"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.191667, 0.4375, 0.258333), Vec3::new(0.25, 0.5625, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true && it["propagule_stage"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.191667, 0.625, 0.258333), Vec3::new(0.25, 0.375, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["hanging"] == true && it["propagule_stage"] == 0,
        components: [SelectionBoxComponent::new(Vec3::new(0.191667, 0.75, 0.258333), Vec3::new(0.25, 0.25, 0.25))]
    }),
];
