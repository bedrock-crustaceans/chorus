use crate::connections::RawPacketReceived;
use crate::protocol::codec::{Packet as PacketType, PacketDyn};
use crate::session::Session;
use crate::session::state::SessionState;
use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{BoxedSystem, DynParamBuilder, DynSystemParam, ParamBuilder, SystemParamBuilder};
use std::any::Any;
use std::collections::HashMap;

#[derive(Debug)]
pub struct PacketReceived<P> {
    pub entity: Entity,
    pub sequence: u64,
    pub packet: P,
}

impl<P: Send + Sync + 'static> Message for PacketReceived<P> {}

type Route = fn(&mut DynSystemParam, Entity, u64, Box<dyn PacketDyn>);

struct PacketRoute {
    id: u16,
    route: Route,
    writer: fn() -> DynParamBuilder<'static>,
    play_only: bool,
}

#[derive(Resource, Default)]
pub struct PacketRoutes {
    routes: Vec<PacketRoute>,
    by_id: HashMap<u16, usize>,
}

impl PacketRoutes {
    fn add<P: PacketType>(&mut self, play_only: bool) {
        if let Some(&index) = self.by_id.get(&P::ID) {
            self.routes[index].play_only |= play_only;
            return;
        }
        self.by_id.insert(P::ID, self.routes.len());
        self.routes.push(PacketRoute {
            id: P::ID,
            route: route::<P>,
            writer: || DynParamBuilder::new::<MessageWriter<PacketReceived<P>>>(ParamBuilder),
            play_only,
        });
    }

    pub fn is_routed(&self, id: u16) -> bool {
        self.by_id.contains_key(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.routes.iter().map(|route| route.id)
    }
}

fn route<P: PacketType>(writer: &mut DynSystemParam, entity: Entity, sequence: u64, packet: Box<dyn PacketDyn>) {
    let packet: Box<dyn Any> = packet;
    let (Ok(packet), Some(mut writer)) = (packet.downcast::<P>(), writer.downcast_mut::<MessageWriter<PacketReceived<P>>>()) else {
        return;
    };
    writer.write(PacketReceived { entity, sequence, packet: *packet });
}

pub fn in_arrival_order<T>(mut received: Vec<(u64, T)>) -> impl Iterator<Item = T> {
    received.sort_by_key(|(sequence, _)| *sequence);
    received.into_iter().map(|(_, item)| item)
}

pub fn write_in_arrival_order<M: Message>(writer: &mut MessageWriter<M>, decoded: Vec<(u64, M)>) {
    for message in in_arrival_order(decoded) {
        writer.write(message);
    }
}

pub trait PacketRoutingAppExt {
    fn route_packet<P: PacketType>(&mut self) -> &mut Self;

    /// Like [`Self::route_packet`], for a packet that is dropped unless its session is in play.
    fn route_play_packet<P: PacketType>(&mut self) -> &mut Self;
}

impl PacketRoutingAppExt for App {
    fn route_packet<P: PacketType>(&mut self) -> &mut Self {
        self.add_message::<PacketReceived<P>>();
        self.world_mut().get_resource_or_init::<PacketRoutes>().add::<P>(false);
        self
    }

    fn route_play_packet<P: PacketType>(&mut self) -> &mut Self {
        self.add_message::<PacketReceived<P>>();
        self.world_mut().get_resource_or_init::<PacketRoutes>().add::<P>(true);
        self
    }
}

pub fn packet_router(world: &mut World) -> BoxedSystem {
    let writers: Vec<DynParamBuilder<'static>> = world.get_resource_or_init::<PacketRoutes>().routes.iter().map(|route| (route.writer)()).collect();
    let system = (ParamBuilder, ParamBuilder, ParamBuilder, ParamBuilder, writers).build_state(world).build_system(route_packets);
    Box::new(system)
}

fn route_packets(mut received: MessageReader<RawPacketReceived>, routes: Res<PacketRoutes>, mut sessions: Query<&mut Session>, mut sequence: Local<u64>, mut writers: Vec<DynSystemParam>) {
    for message in received.read() {
        *sequence += 1;
        if sessions.get(message.entity).is_ok_and(|session| !session.is_logged_in()) {
            continue;
        }
        let id = message.packet.as_ref().id();
        let Some(&index) = routes.by_id.get(&id) else {
            count_unrouted(&mut sessions, message);
            continue;
        };
        if routes.routes[index].play_only && sessions.get(message.entity).is_ok_and(|session| !session.is_playing()) {
            continue;
        }
        (routes.routes[index].route)(&mut writers[index], message.entity, *sequence, message.packet.clone().into());
    }
}

fn count_unrouted(sessions: &mut Query<&mut Session>, message: &RawPacketReceived) {
    let Ok(mut session) = sessions.get_mut(message.entity) else { return };
    if session.get_state() < SessionState::Setup {
        return;
    }
    let count = session.unhandled_packets.entry(message.packet.as_ref().meta().name).or_insert(0);
    *count = count.saturating_add(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::login_config;
    use crate::protocol::BedrockProtocol;
    use crate::session::state::SessionStateChanged;
    use crate::transport::SessionId;
    use bedrock::protocol::v662::enums::PlayStatus;
    use bedrock::protocol::v662::packets::PlayStatusPacket;
    use bedrock::protocol::v662::packets::SetTimePacket;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use chorus_core::config::{NetworkConfig, ServerConfig};

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<RawPacketReceived>().route_packet::<SetTimePacket>().route_packet::<SetTimePacket>();
        let router = packet_router(app.world_mut());
        app.add_systems(bevy_app::Update, router);
        app
    }

    fn set_time(time: i32) -> BedrockProtocol {
        BedrockProtocol::SetTimePacket(SetTimePacket { time }.into())
    }

    fn session(app: &mut App, state: SessionState, closed: bool) -> Entity {
        let entity = app.world_mut().spawn_empty().id();
        let (server, network) = (ServerConfig::default(), NetworkConfig::default());
        let id = SessionId::new("test", "1", false);
        let session = Session::new(entity, id.clone(), login_config(&server, &network, &id), &network.limits);
        app.world_mut().entity_mut(entity).insert(session);
        app.world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                let mut session = sessions.get_mut(entity).unwrap();
                session.set_state(state.clone(), &mut writer);
                if closed {
                    session.close(None);
                }
            })
            .unwrap();
        entity
    }

    fn routed(app: &mut App, entity: Entity) -> usize {
        app.world_mut().write_message(RawPacketReceived { entity, packet: set_time(1) });
        app.update();
        app.world_mut().resource_mut::<Messages<PacketReceived<SetTimePacket>>>().drain().count()
    }

    #[test]
    fn packets_of_closed_sessions_and_before_the_login_are_dropped() {
        let mut app = app();
        app.add_message::<SessionStateChanged>();
        for (state, closed, expected) in [
            (SessionState::Negotiating, false, 0),
            (SessionState::Resource, false, 1),
            (SessionState::Setup, false, 1),
            (SessionState::Play, false, 1),
            (SessionState::Resource, true, 0),
            (SessionState::Play, true, 0),
        ] {
            let entity = session(&mut app, state.clone(), closed);
            assert_eq!(routed(&mut app, entity), expected, "{state:?} closed={closed}");
        }
    }

    #[test]
    fn a_play_packet_needs_a_playing_session_however_often_it_is_routed() {
        let mut app = app();
        app.add_message::<SessionStateChanged>().route_play_packet::<SetTimePacket>().route_packet::<SetTimePacket>();
        for (state, expected) in [(SessionState::Resource, 0), (SessionState::Setup, 0), (SessionState::Play, 1)] {
            let entity = session(&mut app, state.clone(), false);
            assert_eq!(routed(&mut app, entity), expected, "{state:?}");
        }
    }

    #[test]
    fn routed_packets_arrive_typed_in_order_with_increasing_sequences() {
        let mut app = app();
        let entity = app.world_mut().spawn_empty().id();
        for packet in [
            set_time(1),
            BedrockProtocol::PlayStatusPacket(PlayStatusPacket { status: PlayStatus::LoginSuccess }.into()),
            set_time(2),
        ] {
            app.world_mut().write_message(RawPacketReceived { entity, packet });
        }
        app.update();

        let messages = app.world().resource::<Messages<PacketReceived<SetTimePacket>>>();
        let routed: Vec<(i32, u64)> = messages.iter_current_update_messages().map(|message| (message.packet.time, message.sequence)).collect();
        assert_eq!(routed.len(), 2);
        assert_eq!(routed[0].0, 1);
        assert_eq!(routed[1].0, 2);
        assert!(routed[0].1 < routed[1].1);
        assert_eq!(app.world().resource::<PacketRoutes>().ids().count(), 1);
    }
}
