use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.125, 0.125), size: Vec3::new(0.0625, 0.75, 0.75), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [CollisionBoxComponent { origin: Vec3::new(0.125, 0.125, 0.0), size: Vec3::new(0.75, 0.75, 0.0625), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [CollisionBoxComponent { origin: Vec3::new(0.125, 0.0, 0.125), size: Vec3::new(0.75, 0.0625, 0.75), enabled: false }]
    }),
];
