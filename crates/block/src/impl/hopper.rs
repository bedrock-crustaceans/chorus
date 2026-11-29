use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::inventory_component::{HOPPER_SLOTS, InventoryComponent, InventorySharing};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::component::window_component::{WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::{FACING_DIRECTION, TOGGLE_BIT};
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static HOPPER: BlockDefinition = const_block! {
    identifier: block_id::HOPPER,
    states: [FACING_DIRECTION, TOGGLE_BIT],
    components: [
        BlockEntityComponent::movable("Hopper"),
        InventoryComponent::storage(HOPPER_SLOTS, InventorySharing::Own),
        RedstoneComponent::new(RedstoneDevice::Hopper),
        WindowComponent { window: WindowKind::Hopper, opening: None },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(3.0),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.25, 0.0), Vec3::new(1.0, 0.75, 1.0)),
        liquid::CONTAINS_WATER,
        SupportComponent::TOP,
    ],
    permutations: [],
};
