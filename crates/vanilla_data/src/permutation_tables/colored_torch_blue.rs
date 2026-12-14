use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["torch_facing_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.2, 0.35), Vec3::new(0.3, 0.6, 0.3))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["torch_facing_direction"] == "north",
        components: [SelectionBoxComponent::new(Vec3::new(0.35, 0.2, 0.0), Vec3::new(0.3, 0.6, 0.3))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["torch_facing_direction"] == "south",
        components: [SelectionBoxComponent::new(Vec3::new(0.35, 0.2, 0.7), Vec3::new(0.3, 0.6, 0.3))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["torch_facing_direction"] == "east",
        components: [SelectionBoxComponent::new(Vec3::new(0.7, 0.2, 0.35), Vec3::new(0.3, 0.6, 0.3))]
    }),
];
