use crate::block_id;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::placement_component::{PlacementComponent, PlacementOrientation};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::window_component::{OpeningFeedback, OpeningSounds, WindowComponent};
use chorus_block::const_block;
use chorus_block::state::common::{FACING_DIRECTION, OPEN_BIT};

pub static BARREL: BlockDefinition = const_block! {
    identifier: block_id::BARREL,
    states: [FACING_DIRECTION, OPEN_BIT],
    components: [
        ExplosionResistanceComponent { resistance: 2.5 },
        BlockEntityComponent::movable("Barrel"),
        InventoryComponent::storage(CHEST_SLOTS, InventorySharing::Own),
        WindowComponent { window: window_kind::CHEST, opening: Some(OpeningFeedback::OpenBit(OpeningSounds::new("block.barrel.open", "block.barrel.close"))) },
        PlacementComponent { orientation: PlacementOrientation::PitchFacing },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        MineableComponent::hardness(2.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("wood")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
