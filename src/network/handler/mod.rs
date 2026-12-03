use crate::command::dispatch::{CommandStage, dispatch_commands, has_pending_commands, request_commands};
use crate::command::r#impl::locate::{deliver_locates, has_pending_locates};
use crate::network::handler::login::handle_login;
use crate::network::handler::play::{handle_play, on_enter_play, on_quit};
use crate::network::handler::resource::handle_resource;
use crate::network::handler::setup::{handle_setup, on_enter_setup};
use crate::registry::command_registry::CommandRegistry;
use crate::schedule::{PlayerStage, Players, Receive, ReceiveStage};
use crate::vanilla::block::decode_block_actions;
use crate::vanilla::commands::broadcast_command_updates;
use crate::vanilla::inventory::send_initial_inventory;
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod form;
pub mod login;
pub mod play;
pub mod resource;
pub mod setup;

pub use chorus_network::PacketReceivedMessage;

pub struct PacketHandlers;

impl Plugin for PacketHandlers {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Players,
            (CommandStage::Request, CommandStage::Resolve, CommandStage::Apply, CommandStage::Done)
                .chain()
                .in_set(PlayerStage::Request),
        )
        .add_systems(
            Receive,
            (
                (
                    (handle_login, handle_resource).chain(),
                    (on_enter_setup, handle_setup).chain(),
                    (on_enter_play, send_initial_inventory, handle_play, on_quit).chain(),
                )
                    .chain()
                    .in_set(ReceiveStage::Connect),
                decode_block_actions.in_set(ReceiveStage::Decode),
            ),
        )
        .add_systems(
            Players,
            (
                request_commands.in_set(CommandStage::Request),
                (dispatch_commands.run_if(has_pending_commands), deliver_locates.run_if(has_pending_locates))
                    .chain()
                    .in_set(CommandStage::Apply),
                (broadcast_command_updates, CommandRegistry::emit_soft_enum_updates).chain().in_set(CommandStage::Done),
            ),
        );
    }
}
