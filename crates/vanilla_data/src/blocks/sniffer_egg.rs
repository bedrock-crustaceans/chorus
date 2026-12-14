use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::CRACKED_STATE;
use glam::Vec3;

pub static SNIFFER_EGG: BlockDefinition = const_block! {
    identifier: block_id::SNIFFER_EGG,
    states: [CRACKED_STATE],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.5 },
        MapColorComponent { r: 153, g: 51, b: 51, a: 255 },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.75)),
        LightDampeningComponent { dampening: 0 },
        SupportComponent::POST,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.75)),
    ],
    permutations: [],
};
