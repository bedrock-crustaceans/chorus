use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{LEVER_DIRECTION, OPEN_BIT};
use crate::tick::vanilla::liquid;

pub static LEVER: BlockDefinition = const_block! {
    identifier: block_id::LEVER,
    states: [LEVER_DIRECTION, OPEN_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::Lever),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
