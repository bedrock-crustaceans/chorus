use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::shape;
use crate::signal;
use crate::survival;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{RAIL_DATA_BIT, RAIL_DIRECTION_6};
use glam::Vec3;

pub static ACTIVATOR_RAIL: BlockDefinition = const_block! {
    identifier: block_id::ACTIVATOR_RAIL,
    states: [RAIL_DATA_BIT, RAIL_DIRECTION_6],
    components: [
        shape::STRAIGHT_RAIL,
        placement::RAIL,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.7 },
        signal::RAIL,
        signal::reaction::POWERED_RAIL,
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        CollisionBoxComponent::Disabled,
        liquid::BROKEN_BY_WATER_AND_LAVA,
        SurvivalComponent::new(survival::RAIL, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("rail")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::rail::PERMUTATIONS,
};
