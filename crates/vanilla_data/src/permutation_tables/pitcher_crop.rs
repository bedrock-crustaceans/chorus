use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1 && it["upper_block_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.1875, -0.0625, 0.1875), Vec3::new(0.625, 0.9375, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["growth"] == 2 || it["growth"] == 3 || it["growth"] == 4 || it["growth"] == 5 || it["growth"] == 6 || it["growth"] == 7) && it["upper_block_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.1875, -0.0625, 0.1875), Vec3::new(0.625, 1.0625, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 3 && it["upper_block_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 0.6875, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 0 && it["upper_block_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, -0.0625, 0.3125), Vec3::new(0.375, 0.25, 0.375))]
    }),
];
