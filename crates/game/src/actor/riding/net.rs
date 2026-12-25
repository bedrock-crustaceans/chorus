use crate::actor::riding::{DismountRequest, LinkKind, Passengers, RideLinked, Rideable, Riding, link_kind};
use crate::actor::viewers::{ActorShown, Viewers};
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
use bevy_ecs::prelude::{Entity, Has, Query};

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

type Vehicle = (&'static ActorId, &'static Rideable, &'static Passengers, Option<&'static Viewers>);

/// A client forgets the links of actors that leave its view, and never had those from before it came.
pub fn send_links_to_new_viewers(
    mut shown: MessageReader<ActorShown>,
    riders: Query<&Riding>,
    vehicles: Query<Vehicle>,
    actors: Query<(&ActorId, Option<&Viewers>)>,
    mut sessions: Query<&mut Session>,
) {
    let mut sent: Vec<(Entity, Entity, Entity)> = Vec::new();
    for &ActorShown { actor, viewer } in shown.read() {
        let sees = |entity: Entity, viewers: Option<&Viewers>| entity == viewer || viewers.is_some_and(|viewers| viewers.0.contains(&viewer));
        let own = riders.get(actor).ok().map(|riding| riding.vehicle);
        for vehicle in [Some(actor), own].into_iter().flatten() {
            let Ok((vehicle_id, rideable, passengers, viewers)) = vehicles.get(vehicle) else { continue };
            if !sees(vehicle, viewers) {
                continue;
            }
            for (index, &passenger) in passengers.0.iter().enumerate() {
                let Ok((passenger_id, viewers)) = actors.get(passenger) else { continue };
                let link = (viewer, vehicle, passenger);
                if (vehicle != actor && passenger != actor) || !sees(passenger, viewers) || sent.contains(&link) {
                    continue;
                }
                if let Ok(mut session) = sessions.get_mut(viewer) {
                    session.send(link_packet(vehicle_id.unique_id, passenger_id.unique_id, link_kind(rideable, index)));
                }
                sent.push(link);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::riding::{DismountStyle, Steering};
    use crate::core::config::NetworkLimitsConfig;
    use crate::movement::vehicle::Seat;
    use crate::network::session::login::LoginConfig;
    use crate::network::transport::SessionId;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use glam::Vec3;

    fn viewer(world: &mut World) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId::new("test", "viewer", false),
            LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: Default::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        world.spawn(session).id()
    }

    fn rideable() -> Rideable {
        let seat = Seat {
            position: Vec3::ZERO,
            min_riders: 0,
            max_riders: 2,
            lock_rotation: None,
        };
        Rideable {
            seats: vec![seat, seat],
            controlling_seat: 0,
            scale: 1.0,
            dismount: DismountStyle::Eject,
            steering: Steering::Ridden,
        }
    }

    fn actor(world: &mut World, id: i64, viewers: &[Entity]) -> Entity {
        let actor = ActorId { unique_id: id, runtime_id: id as u64 };
        world.spawn((actor, Viewers(viewers.iter().copied().collect()))).id()
    }

    fn links(world: &mut World, viewer: Entity, shown: &[Entity]) -> Vec<(i64, i64, bool)> {
        world.insert_resource(Messages::<ActorShown>::default());
        for &actor in shown {
            world.write_message(ActorShown { actor, viewer });
        }
        world.run_system_once(send_links_to_new_viewers).unwrap();
        let queued = world.get::<Session>(viewer).unwrap().queued();
        queued
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::SetActorLinkPacket(packet) => {
                    let link = &packet.link;
                    Some((link.actor_unique_id_a.0, link.actor_unique_id_b.0, matches!(link.link_type, ActorLinkType::Riding)))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn who_comes_later_is_told_who_rides_what_once_both_are_seen() {
        let mut world = World::new();
        let late = viewer(&mut world);
        let vehicle = actor(&mut world, 1, &[late]);
        let driver = actor(&mut world, 2, &[late]);
        let hidden = actor(&mut world, 3, &[]);
        world.entity_mut(vehicle).insert((rideable(), Passengers(vec![driver, hidden])));
        for rider in [driver, hidden] {
            world.entity_mut(rider).insert(Riding { vehicle });
        }
        let driving = (1, 2, true);
        assert_eq!(links(&mut world, late, &[vehicle, driver]), [driving]);

        world.get_mut::<Viewers>(hidden).unwrap().0.insert(late);
        assert_eq!(links(&mut world, late, &[hidden]), [driving, (1, 3, false)]);
    }

    #[test]
    fn a_rider_is_not_linked_to_a_vehicle_that_is_not_seen() {
        let mut world = World::new();
        let late = viewer(&mut world);
        let vehicle = actor(&mut world, 1, &[]);
        let driver = actor(&mut world, 2, &[late]);
        world.entity_mut(vehicle).insert((rideable(), Passengers(vec![driver])));
        world.entity_mut(driver).insert(Riding { vehicle });
        assert!(links(&mut world, late, &[driver]).is_empty());
    }
}
