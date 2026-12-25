pub mod block_window;
pub mod container;
pub mod craft;
pub mod messages;
pub mod mining;
pub mod net;
pub mod offers;
pub mod pick;
pub mod requests;
pub mod slots;
pub mod stack_request;
pub mod systems;
pub mod virtual_container;
pub mod window;

pub use craft::{CraftAttempt, CraftStation};
pub use messages::InventoryActivity;
pub use offers::{CraftOffer, CraftOffers, OfferCost};
pub use pick::picked_item;
pub use requests::{InventoryOutcome, InventoryRequest, InventoryRequestAttempt, InventoryRequested, InventoryResolved, RequestTag, SlotSnapshot};
pub use slots::{ARMOR_SIZE, EnderChest, HOTBAR_SIZE, Inventory, MAIN_SIZE, OFFHAND_SIZE, PlayerInventory, UI_CRAFTING, UI_CURSOR, UI_LARGE_GRID, UI_SIZE, UI_SMALL_GRID};
pub use systems::InventoryStage;

use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use bedrock::protocol::v662::packets::BlockPickRequestPacket;
use bedrock::protocol::v662::packets::ItemStackRequestPacket;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v898::packets::InteractPacket;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;

pub struct InventoryPlugin;

impl bevy_app::Plugin for InventoryPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        app.register_required_components::<crate::player::Player, PlayerInventory>()
            .register_required_components::<crate::player::Player, CraftOffers>();
        use bevy_ecs::schedule::IntoScheduleConfigs;
        app.add_message::<InventoryRequested>()
            .add_message::<InventoryActivity>()
            .add_message::<InventoryResolved>()
            .configure_sets(
                crate::schedule::Players,
                (InventoryStage::Handle, InventoryStage::Encode).chain().in_set(crate::schedule::PlayerStage::Request),
            )
            .add_systems(
                crate::schedule::Players,
                (craft::review_crafts, systems::handle_inventory_requests).chain().in_set(InventoryStage::Handle),
            );
        app.route_packet::<InteractPacket<BedrockProtocol>>()
            .route_packet::<ContainerClosePacket<BedrockProtocol>>()
            .route_packet::<MobEquipmentPacket<BedrockProtocol>>()
            .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .route_packet::<BlockPickRequestPacket<BedrockProtocol>>()
            .route_packet::<ItemStackRequestPacket<BedrockProtocol>>()
            .route_packet::<PlayerAuthInputPacket<BedrockProtocol>>()
            .init_resource::<net::InventoryReplies>()
            .init_resource::<mining::MineRequests>()
            .add_systems(
                crate::schedule::Receive,
                (net::decode_inventory_requests, mining::decode_mine_requests).in_set(crate::schedule::ReceiveStage::Decode),
            )
            .add_systems(crate::schedule::Players, net::send_inventory_results.in_set(InventoryStage::Encode))
            .add_systems(
                crate::schedule::Actors,
                (net::sync_player_inventories, mining::answer_mine_requests).chain().in_set(crate::schedule::SyncStage::State),
            );
    }
}

pub trait InventoryCommandsExt {
    fn give(&mut self, item: crate::item::item_stack::ItemStack) -> &mut Self;
    fn set_slot(&mut self, slot: usize, item: crate::item::item_stack::ItemStack) -> &mut Self;
    fn clear_inventory(&mut self) -> &mut Self;
    fn clear_cursor(&mut self) -> &mut Self;
}

fn change_inventory(entity: bevy_ecs::prelude::EntityWorldMut, change: impl FnOnce(&mut PlayerInventory, &crate::item::item_registry::ItemRegistry)) {
    let id = entity.id();
    let world = entity.into_world_mut();
    world.resource_scope(|world, items: bevy_ecs::prelude::Mut<crate::item::item_registry::ItemRegistry>| {
        if let Some(mut inventory) = world.get_mut::<PlayerInventory>(id) {
            change(&mut inventory, &items);
        }
    });
}

impl InventoryCommandsExt for bevy_ecs::prelude::EntityCommands<'_> {
    fn give(&mut self, item: crate::item::item_stack::ItemStack) -> &mut Self {
        self.queue(move |entity: bevy_ecs::prelude::EntityWorldMut| {
            change_inventory(entity, |inventory, items| {
                let max_stack = items.max_stack_size(item.id);
                inventory.main_mut().add(item, max_stack);
            })
        })
    }

    fn set_slot(&mut self, slot: usize, item: crate::item::item_stack::ItemStack) -> &mut Self {
        self.queue(move |entity: bevy_ecs::prelude::EntityWorldMut| {
            change_inventory(entity, |inventory, _| {
                inventory.main_mut().set(slot, item);
            })
        })
    }

    fn clear_inventory(&mut self) -> &mut Self {
        self.queue(|entity: bevy_ecs::prelude::EntityWorldMut| {
            change_inventory(entity, |inventory, _| {
                inventory.take_all();
            })
        })
    }

    fn clear_cursor(&mut self) -> &mut Self {
        self.queue(|entity: bevy_ecs::prelude::EntityWorldMut| {
            change_inventory(entity, |inventory, _| {
                inventory.ui_mut().set(UI_CURSOR, crate::item::item_stack::ItemStack::air());
            })
        })
    }
}
