use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.40625, 0.0, 0.40625), Vec3::new(0.1875, 1.0, 0.1875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["pillar_axis"] == "z",
        components: [CollisionBoxComponent::new(Vec3::new(0.40625, 0.40625, 0.0), Vec3::new(0.1875, 0.1875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["pillar_axis"] == "x",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.40625, 0.40625), Vec3::new(1.0, 0.1875, 0.1875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["pillar_axis"] == "y",
        components: [SupportComponent::POST]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["pillar_axis"] == "x",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.40625, 0.40625), Vec3::new(1.0, 0.1875, 0.1875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["pillar_axis"] == "z",
        components: [SelectionBoxComponent::new(Vec3::new(0.40625, 0.40625, 0.0), Vec3::new(0.1875, 0.1875, 1.0))]
    }),
];
