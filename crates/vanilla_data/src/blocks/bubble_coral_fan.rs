use crate::block_id;
use crate::placement;
use crate::survival;
use crate::tick;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::drying_component::{DryingComponent, Wetness};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::wall_variant_component::WallVariantComponent;
use chorus_block::const_block;
use chorus_block::state::common::CORAL_FAN_DIRECTION;
use glam::Vec3;

pub static BUBBLE_CORAL_FAN: BlockDefinition = const_block! {
    identifier: block_id::BUBBLE_CORAL_FAN,
    states: [CORAL_FAN_DIRECTION],
    components: [
        DryingComponent::into_block(Wetness::Submerged, block_id::DEAD_BUBBLE_CORAL_FAN),
        tick::CORAL_FAN_UPDATE,
        placement::CORAL_FAN,
        WallVariantComponent::new(block_id::BUBBLE_CORAL_WALL_FAN),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.0 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SurvivalComponent::new(survival::CORAL, Unmet::Break),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.016667, 0.0, 0.083333), Vec3::new(0.6, 0.4, 0.6)),
    ],
    permutations: [],
};
