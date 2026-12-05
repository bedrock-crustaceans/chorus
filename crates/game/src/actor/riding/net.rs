use crate::actor::riding::{DismountRequest, LinkKind, RideLinked, Riding};
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::protocol::BedrockProtocol;
use crate::protocol::PacketReceived;
use bedrock::protocol::v662::enums::ActorLinkType;
use bedrock::protocol::v662::packets::SetActorLinkPacket;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v712::types::ActorLink;
use bedrock::protocol::v898::packets::InteractPacket;
use bedrock::protocol::v898::packets::InteractPacketAction;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Has, Query};

pub fn decode_stop_riding(mut packets: MessageReader<PacketReceived<InteractPacket<BedrockProtocol>>>, riders: Query<Has<Riding>>, mut dismounts: MessageWriter<DismountRequest>) {
    for received in packets.read() {
        let packet = &received.packet;
        if matches!(packet.action, InteractPacketAction::StopRiding) && riders.get(received.entity).is_ok_and(|riding| riding) {
            dismounts.write(DismountRequest { rider: received.entity });
        }
    }
}

pub fn link_packet(vehicle: i64, passenger: i64, kind: LinkKind) -> BedrockProtocol {
    let link_type = match kind {
        LinkKind::Driver => ActorLinkType::Riding,
        LinkKind::Passenger => ActorLinkType::Passenger,
        LinkKind::Removed => ActorLinkType::None,
    };
    BedrockProtocol::SetActorLinkPacket(
        SetActorLinkPacket {
            link: ActorLink {
                actor_unique_id_a: ActorUniqueID(vehicle),
                actor_unique_id_b: ActorUniqueID(passenger),
                link_type,
                immediate: false,
                passenger_initiated: false,
                vehicle_angular_velocity: 0.0,
            },
        }
        .into(),
    )
}

pub fn send_links(mut links: MessageReader<RideLinked>, actors: Query<(&ActorId, Option<&Viewers>)>, mut sessions: Query<&mut Session>) {
    for link in links.read() {
        let (Ok((vehicle, viewers)), Ok((passenger, _))) = (actors.get(link.vehicle), actors.get(link.passenger)) else {
            continue;
        };
        let packet = link_packet(vehicle.unique_id, passenger.unique_id, link.kind);
        let mut sent_to_passenger = false;
        for viewer in viewers.into_iter().flat_map(|viewers| viewers.0.iter()) {
            sent_to_passenger |= *viewer == link.passenger;
            if let Ok(mut session) = sessions.get_mut(*viewer) {
                session.send(packet.clone());
            }
        }
        if !sent_to_passenger && let Ok(mut session) = sessions.get_mut(link.passenger) {
            session.send(packet);
        }
    }
}
