use crate::block_id;
use crate::support_kind;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bounce_component::BounceComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fall_damage_component::FallDamageComponent;
use chorus_block::component::friction_component::FrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::const_block;
use glam::Vec3;

pub static HONEY_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::HONEY_BLOCK,
    states: [],
    components: [
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.0 },
        FrictionComponent { friction: 0.8 },
        BounceComponent { bounciness: -1.0 },
        MovementComponent { prevents_jumping: true, stand_on_slowdown: true, side_slide: true, ..MovementComponent::DEFAULT },
        FallDamageComponent { multiplier: 0.5 },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Both, sticky: true },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.9375, 0.875)),
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_CLING),
        SelectionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 1.0, 0.875)),
    ],
    permutations: [],
};
