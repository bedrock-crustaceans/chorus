use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.4375), Vec3::new(0.125, 0.375, 0.125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 1,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.4375), Vec3::new(0.375, 0.375, 0.1875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 2,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.375), Vec3::new(0.3125, 0.375, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 3,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.375, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lit"] == true && it["candles"] == 0,
        components: [LightEmissionComponent { emission: 3 }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lit"] == true && it["candles"] == 1,
        components: [LightEmissionComponent { emission: 6 }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lit"] == true && it["candles"] == 2,
        components: [LightEmissionComponent { emission: 9 }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["lit"] == true && it["candles"] == 3,
        components: [LightEmissionComponent { emission: 12 }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.375, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.375), Vec3::new(0.3125, 0.375, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["candles"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.4375), Vec3::new(0.375, 0.375, 0.1875))]
    }),
];
