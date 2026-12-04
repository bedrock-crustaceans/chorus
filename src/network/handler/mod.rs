use crate::network::handler::login::handle_login;
use crate::network::handler::play::{PlayerConnectionMessage, PlayerInputMessage, handle_play, on_enter_play, on_quit};
use crate::network::handler::resource::{ResourcePackResponseMessage, handle_resource};
use crate::network::handler::setup::{handle_setup, on_enter_setup};
use crate::schedule::{Receive, ReceiveStage};
use crate::vanilla::block::decode_block_actions;
use crate::vanilla::inventory::send_initial_inventory;
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod login;
pub mod play;
pub mod resource;
pub mod setup;

pub use chorus_network::PacketReceivedMessage;

pub struct PacketHandlers;

impl Plugin for PacketHandlers {
    fn build(&self, app: &mut App) {
        app.add_message::<PlayerInputMessage>()
            .add_message::<PlayerConnectionMessage>()
            .add_message::<ResourcePackResponseMessage>()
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
            );
    }
}
