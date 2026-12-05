use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 1,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.777_777_8, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 2,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.666_666_6, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 3,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.555_555_5, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 4,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.444_444_42, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 5,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.333_333_3, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 6,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.222_222_21, 1.0), enabled: false }]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["liquid_depth"] == 7,
        components: [CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.111_111_104, 1.0), enabled: false }]
    }),
];
