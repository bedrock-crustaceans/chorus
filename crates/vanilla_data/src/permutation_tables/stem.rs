use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.625, 0.5625, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 0.5625, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 0,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.125, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.25, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.375, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.5, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.5625, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.625, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.75, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 6,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.875, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["growth"] == 7,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.625, 0.5625, 0.25))]
    }),
];
