use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.75, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none" && it["wall_post_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.0), Vec3::new(0.375, 1.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none" && it["wall_post_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 1.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] == "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.75, 1.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none" && it["wall_post_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.3125), Vec3::new(1.0, 1.5, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none" && it["wall_post_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 1.5, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] == "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.75, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] == "none" && it["wall_connection_type_west"] != "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.5, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["wall_connection_type_east"] != "none" && it["wall_connection_type_north"] != "none" && it["wall_connection_type_south"] != "none" && it["wall_connection_type_west"] == "none",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.75, 1.5, 1.0))]
    }),
];
