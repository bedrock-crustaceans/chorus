use crate::block_id;
use crate::stacking;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::climbable_component::ClimbableComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::VINE_DIRECTION_BITS;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static VINE: BlockDefinition = const_block! {
    identifier: block_id::VINE,
    states: [VINE_DIRECTION_BITS],
    components: [
        stacking::FACES,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.2 },
        ClimbableComponent { climbable: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE,
        SurvivalComponent::new(survival::VINE, Unmet::Trim),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 1) || (it["vine_direction_bits"] == 5),
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 2) || (it["vine_direction_bits"] == 6),
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 3) || (it["vine_direction_bits"] == 7) || (it["vine_direction_bits"] == 9) || (it["vine_direction_bits"] == 10) || (it["vine_direction_bits"] == 11) || (it["vine_direction_bits"] == 13) || (it["vine_direction_bits"] == 14) || (it["vine_direction_bits"] == 15),
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 4,
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| (it["vine_direction_bits"] == 8) || (it["vine_direction_bits"] == 12),
            components: [CollisionBoxComponent::Disabled]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 4,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0625))]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.9375), Vec3::new(1.0, 1.0, 0.0625))]
        },
        const_permutation! {
            condition: |it| it["vine_direction_bits"] == 8,
            components: [SelectionBoxComponent::new(Vec3::new(0.9375, 0.0, 0.0), Vec3::new(0.0625, 1.0, 1.0))]
        },
    ],
};
