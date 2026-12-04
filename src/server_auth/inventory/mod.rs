pub mod container;
pub mod messages;
pub mod pick;
pub mod requests;
pub mod stack_request;
pub mod systems;

pub use container::{ARMOR_SIZE, CURSOR_SIZE, EnderChest, HOTBAR_SIZE, Inventory, MAIN_SIZE, OFFHAND_SIZE, PlayerInventory};
pub use messages::{InventoryChangedMessage, InventoryMessage};
pub use pick::picked_item;
pub use requests::{InventoryOutcome, InventoryRequest, InventoryRequestMessage, InventoryResultMessage, RequestTag};
pub use systems::InventoryStage;

pub struct InventoryPlugin;

impl bevy_app::Plugin for InventoryPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        app.register_required_components::<crate::player::Player, PlayerInventory>();
        use bevy_ecs::schedule::IntoScheduleConfigs;
        app.add_message::<InventoryRequestMessage>()
            .add_message::<InventoryMessage>()
            .add_message::<InventoryChangedMessage>()
            .add_message::<InventoryResultMessage>()
            .configure_sets(
                crate::schedule::Players,
                (InventoryStage::Handle, InventoryStage::Encode).chain().in_set(crate::schedule::PlayerStage::Request),
            )
            .add_systems(crate::schedule::Players, systems::handle_inventory_requests.in_set(InventoryStage::Handle));
    }
}
