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
use crate::state::common::{RAIL_DATA_BIT, RAIL_DIRECTION_6};
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static ACTIVATOR_RAIL: BlockDefinition = const_block! {
    identifier: block_id::ACTIVATOR_RAIL,
    states: [RAIL_DATA_BIT, RAIL_DIRECTION_6],
    components: [
        RedstoneComponent::new(RedstoneDevice::PoweredRail { activator: true }),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.5),
        CollisionBoxComponent { origin: Vec3::new(0.0, 0.0, 0.0), size: Vec3::new(1.0, 0.125, 1.0), enabled: false },
        liquid::BROKEN_BY_WATER_AND_LAVA,
    ],
    permutations: [],
};
