use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.75, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.75, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.75), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.0), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.75), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.75, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.0, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.75, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
    }),
];
