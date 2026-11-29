use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::placement_component::{PlacementComponent, PlacementOrientation};
use crate::component::support_component::SupportComponent;
use crate::component::window_component::{OpeningFeedback, WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::{FACING_DIRECTION, OPEN_BIT};

pub static BARREL: BlockDefinition = const_block! {
    identifier: block_id::BARREL,
    states: [FACING_DIRECTION, OPEN_BIT],
    components: [
        BlockEntityComponent::movable("Barrel"),
        InventoryComponent::storage(CHEST_SLOTS, InventorySharing::Own),
        WindowComponent { window: WindowKind::Chest, opening: Some(OpeningFeedback::OpenBit) },
        PlacementComponent { orientation: PlacementOrientation::PitchFacing },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
