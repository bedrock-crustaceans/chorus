use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::redstone_component::{ButtonKind, RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{BUTTON_PRESSED_BIT, FACING_DIRECTION};
use crate::tick::vanilla::liquid;

pub static WOODEN_BUTTON: BlockDefinition = const_block! {
    identifier: block_id::WOODEN_BUTTON,
    states: [BUTTON_PRESSED_BIT, FACING_DIRECTION],
    components: [
        RedstoneComponent::new(RedstoneDevice::Button(ButtonKind::Wood)),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
