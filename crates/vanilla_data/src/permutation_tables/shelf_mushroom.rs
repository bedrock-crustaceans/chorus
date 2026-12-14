use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1 && it["minecraft:cardinal_direction"] == "east",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.375, 0.0625), Vec3::new(0.625, 0.3125, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 0 && it["minecraft:cardinal_direction"] == "east",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.5, 0.1875), Vec3::new(0.4375, 0.1875, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1 && it["minecraft:cardinal_direction"] == "south",
        components: [SelectionBoxComponent::new(Vec3::new(0.0625, 0.375, 0.0), Vec3::new(0.875, 0.3125, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1 && it["minecraft:cardinal_direction"] == "north",
        components: [SelectionBoxComponent::new(Vec3::new(0.0625, 0.375, 0.375), Vec3::new(0.875, 0.3125, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 0 && it["minecraft:cardinal_direction"] == "north",
        components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.5, 0.5625), Vec3::new(0.625, 0.1875, 0.4375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 1 && it["minecraft:cardinal_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.375, 0.0625), Vec3::new(0.625, 0.3125, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["growth"] == 0 && it["minecraft:cardinal_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.5625, 0.5, 0.1875), Vec3::new(0.4375, 0.1875, 0.625))]
    }),
];
