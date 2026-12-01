use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::FACING_DIRECTION;

pub static PISTON: BlockDefinition = const_block! {
    identifier: block_id::PISTON,
    states: [FACING_DIRECTION],
    components: [
        BlockEntityComponent::movable("PistonArm"),
        RedstoneComponent::new(RedstoneDevice::Piston { sticky: false }),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(1.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
