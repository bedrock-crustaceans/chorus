use crate::block_id;
use crate::placement;
use crate::signal;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::inventory_component::{DISPENSER_SLOTS, InventoryComponent, InventorySharing};
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::{FACING_DIRECTION, TRIGGERED_BIT};

pub static DISPENSER: BlockDefinition = const_block! {
    identifier: block_id::DISPENSER,
    states: [FACING_DIRECTION, TRIGGERED_BIT],
    components: [
        ExplosionResistanceComponent { resistance: 3.5 },
        BlockEntityComponent::movable("Dispenser"),
        InventoryComponent::storage(DISPENSER_SLOTS, InventorySharing::Own),
        signal::FACING_DEVICE,
        signal::reaction::DISPENSER,
        placement::LAUNCHER,
        WindowComponent { window: window_kind::DISPENSER, opening: None },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
