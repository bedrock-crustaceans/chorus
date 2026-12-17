use crate::block_id;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use glam::Vec3;

pub static SPORE_BLOSSOM: BlockDefinition = const_block! {
    identifier: block_id::SPORE_BLOSSOM,
    states: [],
    components: [
        BlockEntityComponent::movable("SporeBlossom"),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::Disabled,
        SurvivalComponent::new(survival::SPORE_BLOSSOM, Unmet::Keep),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.15, 0.75, 0.15), Vec3::new(0.7, 0.25, 0.7)),
    ],
    permutations: [],
};
