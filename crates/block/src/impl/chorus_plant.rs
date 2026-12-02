use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{MINECRAFT_CONNECTION_DOWN, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_UP, MINECRAFT_CONNECTION_WEST};
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static CHORUS_PLANT: BlockDefinition = const_block! {
    identifier: block_id::CHORUS_PLANT,
    states: [MINECRAFT_CONNECTION_DOWN, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_UP, MINECRAFT_CONNECTION_WEST],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.4),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::BROKEN_BY_WATER_AND_LAVA,
        SupportComponent::ALL,
        CollisionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.75, 0.75, 0.75)),
    ],
    permutations: [],
};
