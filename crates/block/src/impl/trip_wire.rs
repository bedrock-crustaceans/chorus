use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::internal_friction_component::InternalFrictionComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{ATTACHED_BIT, DISARMED_BIT, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST, POWERED_BIT, SUSPENDED_BIT};
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static TRIP_WIRE: BlockDefinition = const_block! {
    identifier: block_id::TRIP_WIRE,
    states: [ATTACHED_BIT, DISARMED_BIT, POWERED_BIT, SUSPENDED_BIT, MINECRAFT_CONNECTION_EAST, MINECRAFT_CONNECTION_NORTH, MINECRAFT_CONNECTION_SOUTH, MINECRAFT_CONNECTION_WEST],
    components: [
        RedstoneComponent::new(RedstoneDevice::Tripwire),
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.5, 1.0), enabled: false },
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        SolidComponent { solid: false },
    ],
    permutations: [],
};
