use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::climbable_component::ClimbableComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::GROWING_PLANT_AGE;
use glam::Vec3;

pub static CAVE_VINES_HEAD_WITH_BERRIES: BlockDefinition = const_block! {
    identifier: block_id::CAVE_VINES_HEAD_WITH_BERRIES,
    states: [GROWING_PLANT_AGE],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        ClimbableComponent { climbable: true },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightEmissionComponent { emission: 14 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::Disabled,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 1.0, 0.875)),
    ],
    permutations: [],
};
