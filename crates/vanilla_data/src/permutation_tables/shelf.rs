use crate::connection;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |_| true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "west",
        components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "north",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.6875), Vec3::new(1.0, 1.0, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east",
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::West, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "north",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::South, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "west",
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::East, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == false && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == false && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == false && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == false && it["powered_shelf_type"] == 3) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == true && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == true && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == true && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "east" && it["powered_bit"] == true && it["powered_shelf_type"] == 3),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::West))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == false && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == false && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == false && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == false && it["powered_shelf_type"] == 3) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == true && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == true && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == true && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "north" && it["powered_bit"] == true && it["powered_shelf_type"] == 3),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::South))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == false && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == false && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == false && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == false && it["powered_shelf_type"] == 3) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == true && it["powered_shelf_type"] == 0) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == true && it["powered_shelf_type"] == 1) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == true && it["powered_shelf_type"] == 2) || (it["minecraft:cardinal_direction"] == "west" && it["powered_bit"] == true && it["powered_shelf_type"] == 3),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::East))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "east",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "north",
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.6875), Vec3::new(1.0, 1.0, 0.3125))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:cardinal_direction"] == "west",
        components: [SelectionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0), Vec3::new(0.3125, 1.0, 1.0))]
    }),
];
