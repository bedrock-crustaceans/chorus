use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::const_permutation;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 1,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 2,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 3,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 4,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 5,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 6,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 7,
        components: [CollisionBoxComponent::Disabled]
    }),
];
