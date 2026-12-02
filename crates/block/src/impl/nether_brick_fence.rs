use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};

pub static NETHER_BRICK_FENCE: BlockDefinition = const_block! {
    identifier: block_id::NETHER_BRICK_FENCE,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 2, b: 0, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.0),
        CollisionShapeComponent::new(shape::fence),
    ],
    permutations: [],
};
