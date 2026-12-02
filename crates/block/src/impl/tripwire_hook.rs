use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{ATTACHED_BIT, DIRECTION, POWERED_BIT};
use crate::tick::vanilla::liquid;

pub static TRIPWIRE_HOOK: BlockDefinition = const_block! {
    identifier: block_id::TRIPWIRE_HOOK,
    states: [ATTACHED_BIT, DIRECTION, POWERED_BIT],
    components: [
        RedstoneComponent::new(RedstoneDevice::TripwireHook),
        RedstoneComponent::new(RedstoneDevice::TripwireHook),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        liquid::CONTAINS_AND_BROKEN_BY_WATER_AND_LAVA,
        LightDampeningComponent { dampening: 0 },
        CollisionBoxComponent::enabled(false),
    ],
    permutations: [],
};
