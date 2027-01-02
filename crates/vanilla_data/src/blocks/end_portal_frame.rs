use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{END_PORTAL_EYE_BIT, MINECRAFT_CARDINAL_DIRECTION};
use glam::Vec3;

pub static END_PORTAL_FRAME: BlockDefinition = const_block! {
    identifier: block_id::END_PORTAL_FRAME,
    states: [END_PORTAL_EYE_BIT, MINECRAFT_CARDINAL_DIRECTION],
    components: [
        placement::FACING_PLAYER,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 3600000.0 },
        MapColorComponent { r: 102, g: 127, b: 51, a: 255 },
        LightEmissionComponent { emission: 1 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(-1.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.8125, 1.0)),
        TagsComponent::new(&[CowArc::Static("not_feature_replaceable")]),
        SupportComponent::BOTTOM,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.8125, 1.0)),
    ],
    permutations: [],
};
