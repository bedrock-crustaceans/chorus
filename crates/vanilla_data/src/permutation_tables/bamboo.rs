use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[CowArc::Static(&const_permutation! {
    condition: |it| it["bamboo_stalk_thickness"] == "thick",
    components: [
        CollisionBoxComponent::new(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.1875, 1.0, 0.1875)),
        SelectionBoxComponent::new(Vec3::new(0.316667, 0.0, 0.383333), Vec3::new(0.1875, 1.0, 0.1875)),
    ]
})];
