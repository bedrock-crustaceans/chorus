use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bounce_component::BounceComponent;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fall_damage_component::FallDamageComponent;
use chorus_block::component::friction_component::FrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static SLIME: BlockDefinition = const_block! {
    identifier: block_id::SLIME,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.0 },
        FrictionComponent { friction: 0.8 },
        MovementComponent { stand_on_slowdown: true, piston_launch: true, ..MovementComponent::DEFAULT },
        FallDamageComponent { multiplier: 0.0 },
        BounceComponent { bounciness: 1.0 },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 127, g: 178, b: 56, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Both, sticky: true },
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
