use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::inventory_component::{DISPENSER_SLOTS, InventoryComponent, InventorySharing};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::component::window_component::{WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::{FACING_DIRECTION, TRIGGERED_BIT};

pub static DISPENSER: BlockDefinition = const_block! {
    identifier: block_id::DISPENSER,
    states: [FACING_DIRECTION, TRIGGERED_BIT],
    components: [
        BlockEntityComponent::movable("Dispenser"),
        InventoryComponent::storage(DISPENSER_SLOTS, InventorySharing::Own),
        RedstoneComponent::new(RedstoneDevice::Dispenser),
        WindowComponent { window: WindowKind::Dispenser, opening: None },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
