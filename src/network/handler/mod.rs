use crate::Tick;
use crate::command::dispatch::{CommandSet, dispatch_commands, has_pending_commands, request_commands};
use crate::command::r#impl::locate::{deliver_locates, has_pending_locates};
use crate::network::handler::attack::decode_attacks;
use crate::network::handler::block::decode_block_actions;
use crate::network::handler::inventory::{handle_inventory_packets, send_initial_inventory};
use crate::network::handler::item_use::decode_item_use;
use crate::network::handler::login::handle_login;
use crate::network::handler::play::{handle_play, on_enter_play, on_quit};
use crate::network::handler::resource::handle_resource;
use crate::network::handler::setup::{handle_setup, on_enter_setup};
use crate::registry::command_registry::CommandRegistry;
use crate::schedule::GameSet;
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod attack;
pub mod block;
pub mod form;
pub mod inventory;
pub mod item_use;
pub mod login;
pub mod play;
pub mod resource;
pub mod setup;

pub use chorus_network::PacketReceivedMessage;

pub struct PacketHandlers;

impl Plugin for PacketHandlers {
    fn build(&self, app: &mut App) {
        app.configure_sets(Tick, (CommandSet::Request, CommandSet::Resolve, CommandSet::Apply, CommandSet::Done).chain().in_set(GameSet::Input))
            .add_systems(
                Tick,
                (
                    (
                        (handle_login, handle_resource).chain(),
                        (on_enter_setup, handle_setup).chain(),
                        (on_enter_play, send_initial_inventory, handle_play, on_quit).chain(),
                    )
                        .chain()
                        .in_set(GameSet::Connection),
                    (decode_block_actions, decode_item_use, decode_attacks, handle_inventory_packets)
                        .chain()
                        .in_set(GameSet::Input)
                        .before(CommandSet::Request),
                    request_commands.in_set(CommandSet::Request),
                    (dispatch_commands.run_if(has_pending_commands), deliver_locates.run_if(has_pending_locates))
                        .chain()
                        .in_set(CommandSet::Apply),
                    (CommandRegistry::broadcast_command_updates, CommandRegistry::broadcast_soft_enum_updates)
                        .chain()
                        .in_set(CommandSet::Done),
                ),
            );
    }
}
