use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST};
use crate::tick::vanilla::liquid;

pub static GLASS_PANE: BlockDefinition = const_block! {
    identifier: block_id::GLASS_PANE,
    states: [MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.3),
        CollisionShapeComponent::new(shape::pane),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
