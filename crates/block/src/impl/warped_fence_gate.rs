use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT};

pub static WARPED_FENCE_GATE: BlockDefinition = const_block! {
    identifier: block_id::WARPED_FENCE_GATE,
    states: [IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::FenceGate),
        InteractableComponent::always(),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 58, g: 142, b: 140, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.0),
        CollisionShapeComponent::new(shape::fence_gate),
    ],
    permutations: [],
};
