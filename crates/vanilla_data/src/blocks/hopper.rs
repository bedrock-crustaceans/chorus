use crate::block_id;
use crate::placement;
use crate::signal;
use crate::support_kind;
use crate::tick::liquid;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::inventory_component::{HOPPER_SLOTS, InventoryComponent, InventorySharing};
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::state::common::{FACING_DIRECTION, TOGGLE_BIT};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static HOPPER: BlockDefinition = const_block! {
    identifier: block_id::HOPPER,
    states: [FACING_DIRECTION, TOGGLE_BIT],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 4.8 },
        BlockEntityComponent::movable("Hopper"),
        InventoryComponent::storage(HOPPER_SLOTS, InventorySharing::Own),
        signal::FACING_DEVICE,
        signal::reaction::HOPPER,
        placement::HOPPER,
        WindowComponent { window: window_kind::HOPPER, opening: None },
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
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::new(SupportFaces::TOP, support_kind::REFUSES_BUILDABLE),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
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
