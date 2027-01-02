use crate::block_id;
use crate::placement;
use crate::signal;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::{ATTACHMENT, DIRECTION, TOGGLE_BIT};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static BELL: BlockDefinition = const_block! {
    identifier: block_id::BELL,
    states: [ATTACHMENT, DIRECTION, TOGGLE_BIT],
    components: [
        placement::BELL,
        BlockEntityComponent::movable("Bell"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 5.0 },
        signal::WIRE_CONNECTED,
        signal::reaction::BELL,
        MapColorComponent { r: 250, g: 238, b: 77, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.75, 0.5)),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.75, 0.5)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["attachment"] == "multiple",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.5, 1.0))]
        },
        const_permutation! {
            condition: |it| !(it["attachment"] != "multiple" || it["direction"] != 1 && it["direction"] != 3),
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(1.0, 0.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side",
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.75, 0.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.25, 0.25), Vec3::new(0.5, 0.5, 0.75))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(0.75, 0.5, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "standing",
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 0.75, 0.5))]
        },
        const_permutation! {
            condition: |it| !(it["attachment"] != "standing" || it["direction"] != 1 && it["direction"] != 3),
            components: [CollisionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 0.75, 1.0))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "standing" && (it["direction"] == 0 || it["direction"] == 2),
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.25), Vec3::new(1.0, 0.8125, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(0.8125, 0.6875, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "multiple" && (it["direction"] == 1 || it["direction"] == 3),
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.25, 0.25), Vec3::new(1.0, 0.75, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.25, 0.25), Vec3::new(0.8125, 0.6875, 0.5))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "standing" && (it["direction"] == 1 || it["direction"] == 3),
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.5, 0.8125, 1.0))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 0,
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.6875, 0.8125))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "multiple" && (it["direction"] == 0 || it["direction"] == 2),
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.0), Vec3::new(0.5, 0.75, 1.0))]
        },
        const_permutation! {
            condition: |it| it["attachment"] == "side" && it["direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.25, 0.1875), Vec3::new(0.5, 0.6875, 0.8125))]
        },
    ],
};
