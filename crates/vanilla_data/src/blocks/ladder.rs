use crate::block_id;
use crate::placement;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::climbable_component::ClimbableComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::FACING_DIRECTION;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static LADDER: BlockDefinition = const_block! {
    identifier: block_id::LADDER,
    states: [FACING_DIRECTION],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.4 },
        ClimbableComponent { climbable: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.4),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 1.0, 0.0)),
        liquid::CONTAINS_WATER,
        placement::LADDER,
        SurvivalComponent::new(survival::LADDER, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0)),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["facing_direction"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8125), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4,
            components: [CollisionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 5,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.8125), Vec3::new(1.0, 1.0, 0.1875))]
        },
        const_permutation! {
            condition: |it| it["facing_direction"] == 4,
            components: [SelectionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0), Vec3::new(0.1875, 1.0, 1.0))]
        },
    ],
};
