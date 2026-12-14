use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["dripstone_thickness"] == "frustum",
        components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.0, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["dripstone_thickness"] == "merge",
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 1.0, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["dripstone_thickness"] == "middle",
        components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["dripstone_thickness"] == "tip" && it["hanging"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["dripstone_thickness"] == "tip" && it["hanging"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == true && it["dripstone_thickness"] == "tip" && it["hanging"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.6875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == true && it["dripstone_thickness"] == "tip" && it["hanging"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.3125, 0.0), Vec3::new(1.0, 0.6875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "base",
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "middle",
        components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "frustum",
        components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.0, 0.5))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "tip" && it["hanging"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "merge",
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 1.0, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["attached_bit"] == false && it["dripstone_thickness"] == "tip" && it["hanging"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.3125), Vec3::new(0.375, 0.6875, 0.375))]
    }),
];
