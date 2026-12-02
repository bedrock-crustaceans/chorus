use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{CRACKED_STATE, TURTLE_EGG_COUNT};
use glam::Vec3;

pub static TURTLE_EGG: BlockDefinition = const_block! {
    identifier: block_id::TURTLE_EGG,
    states: [CRACKED_STATE, TURTLE_EGG_COUNT],
    components: [
        TransparentComponent { transparent: true },
        MapColorComponent { r: 247, g: 233, b: 163, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.2, 0.0, 0.2), Vec3::new(0.6, 0.45, 0.6)),
    ],
    permutations: [],
};
