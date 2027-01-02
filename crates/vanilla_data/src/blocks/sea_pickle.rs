use crate::block_id;
use crate::stacking;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::drying_component::{DryingComponent, Wetness};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::{CLUSTER_COUNT, DEAD_BIT};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static SEA_PICKLE: BlockDefinition = const_block! {
    identifier: block_id::SEA_PICKLE,
    states: [CLUSTER_COUNT, DEAD_BIT],
    components: [
        DryingComponent::into_state(Wetness::Submerged, "dead_bit"),
        UpdateComponent::Delayed(1),
        stacking::SEA_PICKLES,
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        MapColorComponent { r: 102, g: 127, b: 51, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SurvivalComponent::new(survival::SEA_PICKLE, Unmet::Break),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5, 1.0)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["dead_bit"] == false,
            components: [LightEmissionComponent { emission: 6 }]
        },
        const_permutation! {
            condition: |it| it["cluster_count"] == 1 && it["dead_bit"] == false,
            components: [LightEmissionComponent { emission: 9 }]
        },
        const_permutation! {
            condition: |it| it["cluster_count"] == 2 && it["dead_bit"] == false,
            components: [LightEmissionComponent { emission: 12 }]
        },
        const_permutation! {
            condition: |it| it["cluster_count"] == 3 && it["dead_bit"] == false,
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
