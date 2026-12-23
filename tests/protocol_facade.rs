use chorus::protocol::v662::enums::{InputMode, ItemUseOnActorInventoryTransactionType};
use chorus::protocol::v662::types::InventoryTransactionData;
use chorus::protocol::v2193::packets::{InventoryTransactionPacket, PlayerAuthInputPacket};
use chorus::protocol::{BedrockProtocol, PacketReceived, PacketRoutingAppExt, ProtoVersionPackets};

fn sequence_and_tick(received: &PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>) -> u64 {
    received.sequence + received.packet.client_tick
}

fn is_attack(packet: &InventoryTransactionPacket<BedrockProtocol>) -> bool {
    matches!(&packet.data, InventoryTransactionData::ItemUseOnEntity(data) if data.action_type as u32 == ItemUseOnActorInventoryTransactionType::Attack as u32)
}

#[test]
fn packets_and_their_nested_types_can_be_named_through_the_facade() {
    let mut app = bevy_app::App::new();
    app.route_packet::<PlayerAuthInputPacket<BedrockProtocol>>()
        .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
        .route_packet::<<BedrockProtocol as ProtoVersionPackets>::AnimatePacket>()
        .route_packet::<<BedrockProtocol as ProtoVersionPackets>::NetworkStackLatencyPacket>();
    let _: fn(&PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>) -> u64 = sequence_and_tick;
    let _: fn(&InventoryTransactionPacket<BedrockProtocol>) -> bool = is_attack;
    let _ = InputMode::Mouse;
}
