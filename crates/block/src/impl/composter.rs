use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::state::common::COMPOSTER_FILL_LEVEL;
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static COMPOSTER: BlockDefinition = const_block! {
    identifier: block_id::COMPOSTER,
    states: [COMPOSTER_FILL_LEVEL],
    components: [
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
