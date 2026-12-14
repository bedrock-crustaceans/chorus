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
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.1825, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == false && it["upside_down_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.8175, 0.0), Vec3::new(1.0, 0.1825, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 0 && it["open_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 1 && it["open_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.8175, 0.0, 0.0), Vec3::new(0.1825, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 2 && it["open_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 3 && it["open_bit"] == true,
        components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8175), Vec3::new(1.0, 1.0, 0.1825))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == false && it["upside_down_bit"] == true,
        components: [SupportComponent::new(SupportFaces::TOP, support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == true && it["direction"] == 0,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::West, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == true && it["direction"] == 1,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::East, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == true && it["direction"] == 2,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::North, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == true && it["direction"] == 3,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::South, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["direction"] == 0 && it["open_bit"] == true && it["upside_down_bit"] == false) || (it["direction"] == 0 && it["open_bit"] == true && it["upside_down_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::West))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["direction"] == 1 && it["open_bit"] == true && it["upside_down_bit"] == false) || (it["direction"] == 1 && it["open_bit"] == true && it["upside_down_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::East))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["direction"] == 2 && it["open_bit"] == true && it["upside_down_bit"] == false) || (it["direction"] == 2 && it["open_bit"] == true && it["upside_down_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::North))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| (it["direction"] == 3 && it["open_bit"] == true && it["upside_down_bit"] == false) || (it["direction"] == 3 && it["open_bit"] == true && it["upside_down_bit"] == true),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::South))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 0 && it["open_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0005, 0.0005, 0.0005), Vec3::new(0.182, 0.999, 0.999))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 2 && it["open_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0005, 0.0005, 0.0005), Vec3::new(0.999, 0.999, 0.182))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 3 && it["open_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0005, 0.0005, 0.8175), Vec3::new(0.999, 0.999, 0.182))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["open_bit"] == false && it["upside_down_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0005, 0.8175, 0.0005), Vec3::new(0.999, 0.182, 0.999))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["direction"] == 1 && it["open_bit"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.8175, 0.0005, 0.0005), Vec3::new(0.182, 0.999, 0.999))]
    }),
];
