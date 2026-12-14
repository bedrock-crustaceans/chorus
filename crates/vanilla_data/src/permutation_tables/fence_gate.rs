use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_component::ConnectionId;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::Disabled]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "south" || it["minecraft:cardinal_direction"] == "north") && it["open_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.5, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "west" || it["minecraft:cardinal_direction"] == "east") && it["open_bit"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["in_wall_bit"] == false && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == false) || (it["in_wall_bit"] == false && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == true) || (it["in_wall_bit"] == false && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == false) || (it["in_wall_bit"] == false && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == true) || (it["in_wall_bit"] == true && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == false) || (it["in_wall_bit"] == true && it["minecraft:cardinal_direction"] == "east" && it["open_bit"] == true) || (it["in_wall_bit"] == true && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == false) || (it["in_wall_bit"] == true && it["minecraft:cardinal_direction"] == "west" && it["open_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::FENCE, ConnectionId::NETHER_BRICK_FENCE, ConnectionId::WALL]), ConnectionFaces::NONE.with(BlockFace::North).with(BlockFace::South))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east" || it["minecraft:cardinal_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0))]
    }),
];
