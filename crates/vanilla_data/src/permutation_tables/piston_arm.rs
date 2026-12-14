use crate::connection;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::const_permutation;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 0,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.75, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.75, 0.0), Vec3::new(1.0, 0.25, 1.0)), CollisionVolume::new(Vec3::new(0.3125, 0.0, 0.3125), Vec3::new(0.375, 0.25, 0.375)), CollisionVolume::new(Vec3::new(0.375, 0.25, 0.375), Vec3::new(0.25, 0.5, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.75), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.0), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.25)), CollisionVolume::new(Vec3::new(0.3125, 0.3125, 0.75), Vec3::new(0.375, 0.375, 0.25)), CollisionVolume::new(Vec3::new(0.375, 0.375, 0.25), Vec3::new(0.25, 0.25, 0.5))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.75, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.0, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [CollisionBoxesComponent::new(&[CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0)), CollisionVolume::new(Vec3::new(0.75, 0.3125, 0.3125), Vec3::new(0.25, 0.375, 0.375)), CollisionVolume::new(Vec3::new(0.25, 0.375, 0.375), Vec3::new(0.5, 0.25, 0.25))])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [SupportComponent::new(SupportFaces::TOP, support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::South, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::North, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::East, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [SupportComponent::new(SupportFaces::NONE.with(BlockFace::West, SupportFace::All), support_kind::REFUSES_CLING)]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 1,
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::Up))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 2,
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::South))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 3,
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::North))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 4,
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::East))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["facing_direction"] == 5,
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::NONE.with(BlockFace::West))]
    }),
];
