use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["suspended_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == true && it["suspended_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0625, 0.0), Vec3::new(1.0, 0.09375, 1.0))]
    }),
];
