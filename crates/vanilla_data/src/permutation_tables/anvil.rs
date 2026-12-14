use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "west") || (it["minecraft:cardinal_direction"] == "east"),
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east" || it["minecraft:cardinal_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 1.0, 0.75))]
    }),
];
