use crate::block_id;
use crate::support_kind;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::COMPOSTER_FILL_LEVEL;
use chorus_block::{const_block, const_permutation};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static COMPOSTER: BlockDefinition = const_block! {
    identifier: block_id::COMPOSTER,
    states: [COMPOSTER_FILL_LEVEL],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.6 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(0.6),
        CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9375, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
            CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
            CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
        ]),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::new(SupportFaces::ALL.with(BlockFace::Up, SupportFace::Outer), support_kind::REFUSES_CLING),
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 0,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 1,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.1875, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 2,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 3,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.4375, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 4,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5625, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 5,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.6875, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
        const_permutation! {
            condition: |it| it["composter_fill_level"] == 6,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.8125, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.0, 0.0), Vec3::new(0.125, 1.0, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.0, 0.875), Vec3::new(0.75, 1.0, 0.125)),
            ])]
        },
    ],
};
