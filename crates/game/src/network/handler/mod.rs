use crate::block_edit::net::decode_block_actions;
use crate::inventory::net::send_initial_inventory;
use crate::network::NetworkSystems;
use crate::network::handler::login::handle_login;
use crate::network::handler::play::{PlayerConnectionChanged, PlayerInputReceived, handle_play, on_enter_play, on_quit};
use crate::network::handler::resource::{ResourcePackResponded, handle_resource};
use crate::network::handler::setup::{handle_setup, on_enter_setup};
use crate::player::movement::locomotion::stop_gliding_without_ability;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::schedule::{Receive, ReceiveStage};
use bedrock::protocol::v662::packets::ModalFormResponsePacket;
use bedrock::protocol::v662::packets::RequestChunkRadiusPacket;
use bedrock::protocol::v662::packets::ResourcePackChunkRequestPacket;
use bedrock::protocol::v662::packets::RespawnPacket;
use bedrock::protocol::v898::packets::CommandRequestPacket;
use bedrock::protocol::v898::packets::TextPacket;
use bedrock::protocol::v2168::packets::ResourcePackClientResponsePacket;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

pub mod login;
pub mod play;
pub mod resource;
pub mod setup;

pub use chorus_network::RawPacketReceived;

pub struct PacketHandlers;

impl Plugin for PacketHandlers {
    fn build(&self, app: &mut App) {
        app.route_play_packet::<PlayerActionPacket<BedrockProtocol>>()
            .route_packet::<RespawnPacket<BedrockProtocol>>()
            .route_packet::<TextPacket<BedrockProtocol>>()
            .route_packet::<CommandRequestPacket<BedrockProtocol>>()
            .route_packet::<ModalFormResponsePacket<BedrockProtocol>>()
            .route_play_packet::<PlayerAuthInputPacket<BedrockProtocol>>()
            .route_play_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .route_packet::<ResourcePackChunkRequestPacket>()
            .route_packet::<ResourcePackClientResponsePacket>()
            .route_packet::<RequestChunkRadiusPacket>()
            .add_message::<PlayerInputReceived>()
            .add_message::<PlayerConnectionChanged>()
            .add_message::<ResourcePackResponded>()
            .add_systems(
                Receive,
                (
                    handle_login.in_set(ReceiveStage::Start).before(NetworkSystems::Route),
                    (
                        handle_resource,
                        (on_enter_setup, handle_setup).chain(),
                        (on_enter_play, send_initial_inventory, stop_gliding_without_ability, handle_play, on_quit).chain(),
                    )
                        .chain()
                        .in_set(ReceiveStage::Connect),
                    decode_block_actions.in_set(ReceiveStage::Decode),
                ),
            );
    }
}
