use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 5 && it["item_frame_photo_bit"] == true) || (it["facing_direction"] == 5 && it["item_frame_map_bit"] == true && it["item_frame_photo_bit"] == false),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 1 && it["item_frame_photo_bit"] == true) || (it["facing_direction"] == 1 && it["item_frame_map_bit"] == true && it["item_frame_photo_bit"] == false),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0625, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 3 && it["item_frame_photo_bit"] == true) || (it["facing_direction"] == 3 && it["item_frame_map_bit"] == true && it["item_frame_photo_bit"] == false),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 2 && it["item_frame_photo_bit"] == true) || (it["facing_direction"] == 2 && it["item_frame_map_bit"] == true && it["item_frame_photo_bit"] == false),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.9375), Vec3::new(1.0, 1.0, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(0.0625, 0.75, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 0.0625, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.75, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.9375), Vec3::new(0.75, 0.75, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.9375, 0.125), Vec3::new(0.75, 0.0625, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["facing_direction"] == 4 && it["item_frame_photo_bit"] == true) || (it["facing_direction"] == 4 && it["item_frame_map_bit"] == true && it["item_frame_photo_bit"] == false),
        components: [SelectionBoxComponent::new(Vec3::new(0.9375, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4 && it["item_frame_map_bit"] == false && it["item_frame_photo_bit"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.9375, 0.125, 0.125), Vec3::new(0.0625, 0.75, 0.75))]
    }),
];
