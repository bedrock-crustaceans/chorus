use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;
use glam::Vec3;

pub static WAXED_WEATHERED_COPPER_GOLEM_STATUE: BlockDefinition = const_block! {
    identifier: block_id::WAXED_WEATHERED_COPPER_GOLEM_STATUE,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.1875), Vec3::new(0.625, 0.875, 0.625)),
    ],
    permutations: [],
};
