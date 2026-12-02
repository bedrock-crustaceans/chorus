use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{DOOR_HINGE_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT, UPPER_BLOCK_BIT};
use crate::tick::vanilla::liquid;

pub static WAXED_OXIDIZED_COPPER_DOOR: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_DOOR,
    states: [DOOR_HINGE_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT, UPPER_BLOCK_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::Door),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 22, g: 126, b: 134, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionShapeComponent::new(shape::door),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
