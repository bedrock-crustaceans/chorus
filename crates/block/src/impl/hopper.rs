use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use crate::component::inventory_component::{HOPPER_SLOTS, InventoryComponent, InventorySharing};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::component::window_component::{WindowComponent, WindowKind};
use crate::state::common::{FACING_DIRECTION, TOGGLE_BIT};
use crate::tick::vanilla::liquid;
use crate::{const_block, const_permutation};
use glam::Vec3;

pub static HOPPER: BlockDefinition = const_block! {
    identifier: block_id::HOPPER,
    states: [FACING_DIRECTION, TOGGLE_BIT],
    components: [
        BlockEntityComponent::movable("Hopper"),
        InventoryComponent::storage(HOPPER_SLOTS, InventorySharing::Own),
        RedstoneComponent::new(RedstoneDevice::Hopper),
        WindowComponent { window: WindowKind::Hopper, opening: None },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.0, 0.625, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
            CollisionVolume::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
            CollisionVolume::new(Vec3::new(0.875, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
            CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.0), Vec3::new(0.75, 0.3125, 0.125)),
            CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.875), Vec3::new(0.75, 0.3125, 0.125)),
            CollisionVolume::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.375, 0.5)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 0.25, 0.25)),
        ]),
        liquid::CONTAINS_WATER,
        SupportComponent::TOP,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["facing_direction"] == 2,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.625, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.0), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.875), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.375, 0.5)),
                CollisionVolume::new(Vec3::new(0.375, 0.25, 0.0), Vec3::new(0.25, 0.25, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 3,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.625, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.0), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.875), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.375, 0.5)),
                CollisionVolume::new(Vec3::new(0.375, 0.25, 0.75), Vec3::new(0.25, 0.25, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.625, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.0), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.875), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.375, 0.5)),
                CollisionVolume::new(Vec3::new(0.0, 0.25, 0.375), Vec3::new(0.25, 0.25, 0.25)),
            ])]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 5,
            components: [CollisionBoxesComponent::new(&[
                CollisionVolume::new(Vec3::new(0.0, 0.625, 0.0), Vec3::new(1.0, 0.0625, 1.0)),
                CollisionVolume::new(Vec3::new(0.0, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.875, 0.6875, 0.0), Vec3::new(0.125, 0.3125, 1.0)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.0), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.125, 0.6875, 0.875), Vec3::new(0.75, 0.3125, 0.125)),
                CollisionVolume::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.375, 0.5)),
                CollisionVolume::new(Vec3::new(0.75, 0.25, 0.375), Vec3::new(0.25, 0.25, 0.25)),
            ])]
        },
    ],
};
