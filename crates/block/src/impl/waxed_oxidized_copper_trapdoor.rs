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
use crate::state::common::{DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT};
use crate::tick::vanilla::liquid;

pub static WAXED_OXIDIZED_COPPER_TRAPDOOR: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_TRAPDOOR,
    states: [DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::Trapdoor),
        InteractableComponent::always(),
        TransparentComponent { transparent: true },
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        CollisionShapeComponent::new(shape::trapdoor),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
