use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_shape_component::CollisionShapeComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::shape;
use crate::state::common::{MINECRAFT_CORNER, UPSIDE_DOWN_BIT, WEIRDO_DIRECTION};
use crate::tick::vanilla::liquid;

pub static LIGHT_GRAY_WOOL_STAIRS: BlockDefinition = const_block! {
    identifier: block_id::LIGHT_GRAY_WOOL_STAIRS,
    states: [UPSIDE_DOWN_BIT, WEIRDO_DIRECTION, MINECRAFT_CORNER],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 153, b: 153, a: 255 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(0.8),
        CollisionShapeComponent::new(shape::stairs),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
