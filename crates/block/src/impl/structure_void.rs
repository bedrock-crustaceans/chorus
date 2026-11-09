use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::vanilla::liquid;

pub static STRUCTURE_VOID: BlockDefinition = const_block! {
    identifier: block_id::STRUCTURE_VOID,
    states: [],
    components: [
        LightDampeningComponent { dampening: 0 },
        InternalFrictionComponent { internal_friction: 0.95 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::None, sticky: false },
        liquid::BROKEN_BY_LAVA,
        CollisionBoxComponent::enabled(false),
        SupportComponent::ALL,
        SolidComponent { solid: false },
    ],
    permutations: [],
};
