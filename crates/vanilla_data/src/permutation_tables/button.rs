use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.375, 0.3125), Vec3::new(0.0625, 0.25, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == false && it["facing_direction"] == 5,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.375, 0.3125), Vec3::new(0.125, 0.25, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.375), Vec3::new(0.375, 0.0625, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == false && it["facing_direction"] == 1,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.375), Vec3::new(0.375, 0.125, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.375, 0.0), Vec3::new(0.375, 0.25, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == false && it["facing_direction"] == 3,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.375, 0.0), Vec3::new(0.375, 0.25, 0.125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == false && it["facing_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.375, 0.875), Vec3::new(0.375, 0.25, 0.125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 2,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.375, 0.9375), Vec3::new(0.375, 0.25, 0.0625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 0,
        components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.9375, 0.375), Vec3::new(0.375, 0.0625, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == false && it["facing_direction"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.875, 0.375, 0.3125), Vec3::new(0.125, 0.25, 0.375))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["button_pressed_bit"] == true && it["facing_direction"] == 4,
        components: [SelectionBoxComponent::new(Vec3::new(0.9375, 0.375, 0.3125), Vec3::new(0.0625, 0.25, 0.375))]
    }),
];
