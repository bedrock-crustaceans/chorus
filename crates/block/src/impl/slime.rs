use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::bounce_component::BounceComponent;
use crate::component::fall_damage_component::FallDamageComponent;
use crate::component::friction_component::FrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::movement_component::MovementComponent;
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;

pub static SLIME: BlockDefinition = const_block! {
    identifier: block_id::SLIME,
    states: [],
    components: [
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
    ],
    permutations: [],
};
