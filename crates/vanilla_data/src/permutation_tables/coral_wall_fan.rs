use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["coral_direction"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.3, 0.2), Vec3::new(0.6, 0.4, 0.6))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["coral_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.2, 0.3, 0.0), Vec3::new(0.6, 0.4, 0.6))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["coral_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.2, 0.3, 0.4), Vec3::new(0.6, 0.4, 0.6))]
    }),
];
