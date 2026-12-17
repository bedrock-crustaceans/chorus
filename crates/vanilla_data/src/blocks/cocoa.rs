use crate::block_id;
use crate::placement;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::{AGE_3, DIRECTION};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static COCOA: BlockDefinition = const_block! {
    identifier: block_id::COCOA,
    states: [AGE_3, DIRECTION],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 3.0 },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.375, 0.4375, 0.6875), Vec3::new(0.25, 0.3125, 0.25)),
        liquid::BROKEN_BY_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.375, 0.4375, 0.6875), Vec3::new(0.25, 0.3125, 0.25)),
        placement::COCOA,
        PlacedByItemComponent::new("minecraft:cocoa_beans"),
        SurvivalComponent::new(survival::COCOA, Unmet::Break),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["direction"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.0625, 0.4375, 0.375), Vec3::new(0.25, 0.3125, 0.25))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.4375, 0.0625), Vec3::new(0.25, 0.3125, 0.25))]
        },
        const_permutation! {
            condition: |it| it["direction"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.4375, 0.375), Vec3::new(0.25, 0.3125, 0.25))]
        },
        const_permutation! {
            condition: |it| (it["age"] == 1) || (it["age"] == 2),
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.5625), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| !(it["direction"] != 1 || it["age"] != 1 && it["age"] != 2),
            components: [CollisionBoxComponent::new(Vec3::new(0.0625, 0.3125, 0.3125), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| !(it["direction"] != 2 || it["age"] != 1 && it["age"] != 2),
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.0625), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| !(it["direction"] != 3 || it["age"] != 1 && it["age"] != 2),
            components: [CollisionBoxComponent::new(Vec3::new(0.5625, 0.3125, 0.3125), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| it["age"] == 2 && it["direction"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.0625, 0.1875, 0.25), Vec3::new(0.5, 0.5625, 0.5))]
        },
        const_permutation! {
            condition: |it| it["age"] == 1 && it["direction"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.0625, 0.3125, 0.3125), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| it["age"] == 0 && it["direction"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.0625, 0.4375, 0.375), Vec3::new(0.25, 0.3125, 0.25))]
        },
        const_permutation! {
            condition: |it| it["age"] == 2 && it["direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.1875, 0.0625), Vec3::new(0.5, 0.5625, 0.5))]
        },
        const_permutation! {
            condition: |it| it["age"] == 2 && it["direction"] == 0,
            components: [SelectionBoxComponent::new(Vec3::new(0.25, 0.1875, 0.4375), Vec3::new(0.5, 0.5625, 0.5))]
        },
        const_permutation! {
            condition: |it| it["age"] == 1 && it["direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.0625), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| it["age"] == 1 && it["direction"] == 0,
            components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.3125, 0.5625), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| it["age"] == 0 && it["direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.4375, 0.0625), Vec3::new(0.25, 0.3125, 0.25))]
        },
        const_permutation! {
            condition: |it| it["age"] == 2 && it["direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.4375, 0.1875, 0.25), Vec3::new(0.5, 0.5625, 0.5))]
        },
        const_permutation! {
            condition: |it| it["age"] == 1 && it["direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.5625, 0.3125, 0.3125), Vec3::new(0.375, 0.4375, 0.375))]
        },
        const_permutation! {
            condition: |it| it["age"] == 0 && it["direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.6875, 0.4375, 0.375), Vec3::new(0.25, 0.3125, 0.25))]
        },
    ],
};
