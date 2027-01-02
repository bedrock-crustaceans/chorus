use crate::block_id;
use crate::connection;
use crate::stacking;
use crate::support_kind;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::{COVERED_BIT, HEIGHT};
use chorus_block::tick::Melts;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static SNOW_LAYER: BlockDefinition = const_block! {
    identifier: block_id::SNOW_LAYER,
    states: [COVERED_BIT, HEIGHT],
    components: [
        stacking::SNOW,
        Melts::Layer { state: CowArc::Static(&HEIGHT) },
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.1 },
        MapColorComponent { r: 255, g: 255, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SurvivalComponent::new(survival::SNOW_LAYER, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_shovel_item_destructible"), CowArc::Static("snow")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::ALL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
        condition: |it| (it["covered_bit"] == false && it["height"] == 7) || (it["covered_bit"] == true && it["height"] == 7),
        components: [ConnectionRuleComponent::new(Accepts::Only(connection::BLOCK_CONNECTORS), ConnectionFaces::ALL)]
    },
        const_permutation! {
            condition: |it| (it["height"] == 3) || (it["height"] == 4) || (it["height"] == 5) || (it["height"] == 6) || (it["height"] == 7),
            components: [InternalFrictionComponent { internal_friction: 1.0 }]
        },
        const_permutation! {
            condition: |it| it["height"] == 7,
            components: [ReplaceableComponent { replaceable: false }, SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_CLING)]
        },
        const_permutation! {
            condition: |it| it["height"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.375, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 4,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.625, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 6,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.75, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 7,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.375, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 4,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.625, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 5,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.75, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 6,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 1.0))]
        },
        const_permutation! {
            condition: |it| it["height"] == 7,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))]
        },
    ],
};
