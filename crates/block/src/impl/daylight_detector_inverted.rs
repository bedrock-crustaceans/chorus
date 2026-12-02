use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::REDSTONE_SIGNAL;
use glam::Vec3;

pub static DAYLIGHT_DETECTOR_INVERTED: BlockDefinition = const_block! {
    identifier: block_id::DAYLIGHT_DETECTOR_INVERTED,
    states: [REDSTONE_SIGNAL],
    components: [
        RedstoneComponent::new(RedstoneDevice::DaylightDetector { inverted: true }),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.2),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.375, 1.0)),
    ],
    permutations: [],
};
