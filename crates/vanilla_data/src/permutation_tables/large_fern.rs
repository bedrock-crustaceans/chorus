use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[CowArc::Static(&const_permutation! {
    condition: |it| it["upper_block_bit"] == true,
    components: [SelectionBoxComponent::new(Vec3::new(0.116667, 0.0, 0.183333), Vec3::new(0.4, 0.6, 0.4))]
})];
