use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["lever_direction"] == "east",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.25, 0.3125), Vec3::new(0.375, 0.5, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lever_direction"] == "up_east_west" || it["lever_direction"] == "up_north_south",
        components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 0.6, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lever_direction"] == "south",
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.25, 0.0), Vec3::new(0.375, 0.5, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lever_direction"] == "north",
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.25, 0.625), Vec3::new(0.375, 0.5, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lever_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.625, 0.25, 0.3125), Vec3::new(0.375, 0.5, 0.375))]
    }),
];
