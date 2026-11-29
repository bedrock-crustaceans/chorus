use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::placed_by_item_component::PlacedByItemComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{REDSTONE_EAST, REDSTONE_NORTH, REDSTONE_SIGNAL, REDSTONE_SOUTH, REDSTONE_WEST};
use crate::tick::vanilla::liquid;

pub static REDSTONE_WIRE: BlockDefinition = const_block! {
    identifier: block_id::REDSTONE_WIRE,
    states: [REDSTONE_SIGNAL, REDSTONE_EAST, REDSTONE_NORTH, REDSTONE_SOUTH, REDSTONE_WEST],
    components: [
        PlacedByItemComponent { item: "minecraft:redstone" },
        RedstoneComponent::new(RedstoneDevice::Wire),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::enabled(false),
        liquid::BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
