use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true),
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == true),
        components: [CollisionBoxComponent::new(Vec3::new(0.8175, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true),
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8175), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "south" && it["open_bit"] == true),
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8175), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["door_hinge_bit"] == false && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == true) || (it["minecraft:cardinal_direction"] == "north" && it["open_bit"] == false) || (it["door_hinge_bit"] == true && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == true),
        components: [SelectionBoxComponent::new(Vec3::new(0.8175, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
    }),
];
