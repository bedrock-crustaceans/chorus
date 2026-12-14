use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[CowArc::Static(&const_permutation! {
    condition: |it| it["tip"] == true,
    components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(1.0, 0.875, 1.0))]
})];
