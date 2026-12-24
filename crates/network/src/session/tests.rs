use super::*;
use crate::login::login_config;
use crate::protocol::ProtoVersionPackets;
use crate::protocol::codec::Packet;
use bedrock::protocol::v662::packets::RequestChunkRadiusPacket;
use bevy_ecs::message::Messages;
use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use chorus_core::config::{NetworkConfig, ServerConfig};
use std::time::Duration;

const MAX_BATCH: usize = 1024;

fn session() -> Session {
    let (server, network) = (ServerConfig::default(), NetworkConfig::default());
    let id = SessionId::new("test", "1", false);
    Session::new(Entity::PLACEHOLDER, id.clone(), login_config(&server, &network, &id), &network.limits)
}

fn radius_batch(count: usize, compression: Option<&Compression>) -> Vec<u8> {
    let packet = BedrockProtocol::RequestChunkRadiusPacket(RequestChunkRadiusPacket { chunk_radius: 8, max_chunk_radius: 8 }.into());
    version::encode(&vec![packet; count], &mut None, compression, None).unwrap()
}

#[test]
fn a_packet_type_past_its_rate_closes_the_session() {
    let mut session = session();
    let start = Instant::now();

    assert_eq!(session.receive(radius_batch(30, None), MAX_BATCH, start).len(), 30);
    assert_eq!(session.receive(radius_batch(5, None), MAX_BATCH, start + Duration::from_secs(1)).len(), 5);
    assert!(!session.is_closed());

    assert!(session.receive(radius_batch(1, None), MAX_BATCH, start + Duration::from_secs(1)).is_empty());
    assert!(session.is_closed());
}

#[test]
fn packet_types_are_limited_separately() {
    let mut session = session();
    let now = Instant::now();
    let play_status = BedrockProtocol::PlayStatusPacket(PlayStatusPacket { status: PlayStatus::LoginSuccess }.into());
    let unlimited = version::encode(&vec![play_status; 60], &mut None, None, None).unwrap();

    assert_eq!(session.receive(unlimited, MAX_BATCH, now).len(), 60);
    assert_eq!(session.receive(radius_batch(30, None), MAX_BATCH, now).len(), 30);
    assert!(!session.is_closed());
}

#[test]
fn oversized_batches_close_the_session() {
    let zlib = Compression::Zlib { threshold: 1, compression_level: 6 };
    let inflating = radius_batch(1000, Some(&zlib));
    assert!(inflating.len() < MAX_BATCH);

    for (batch, compression) in [(vec![0; MAX_BATCH + 1], None), (vec![u8::MAX; MAX_BATCH + 1], Some(zlib.clone())), (inflating, Some(zlib.clone()))] {
        let mut session = session();
        session.set_compression(compression);
        assert!(session.receive(batch, MAX_BATCH, Instant::now()).is_empty());
        assert!(session.is_closed());
    }
}

#[test]
fn an_undecodable_batch_is_dropped_without_closing_the_session() {
    let mut session = session();
    assert!(session.receive(vec![0], MAX_BATCH, Instant::now()).is_empty());
    assert!(!session.is_closed());
}

#[test]
fn every_default_packet_rate_names_a_real_packet() {
    macro_rules! names {
        ($($packet:ident),* $(,)?) => {
            [$(<<BedrockProtocol as ProtoVersionPackets>::$packet as Packet>::META.name),*]
        };
    }
    let mut names = names![
        AnimatePacket,
        BlockActorDataPacket,
        CommandRequestPacket,
        EmoteListPacket,
        EmotePacket,
        ItemStackRequestPacket,
        ModalFormResponsePacket,
        PlayerSkinPacket,
        RequestChunkRadiusPacket,
        ServerSettingsRequestPacket,
        TextPacket,
    ];
    names.sort_unstable();
    assert_eq!(NetworkLimitsConfig::default().packets.into_keys().collect::<Vec<_>>(), names);
}

fn states_after(mut session: Session, requests: &[SessionState]) -> (SessionState, usize) {
    let mut world = World::new();
    world.init_resource::<Messages<SessionStateChanged>>();
    let requests = requests.to_vec();
    let state = world
        .run_system_once(move |mut writer: MessageWriter<SessionStateChanged>| {
            for state in &requests {
                session.set_state(state.clone(), &mut writer);
            }
            session.get_state()
        })
        .unwrap();
    (state, world.resource::<Messages<SessionStateChanged>>().len())
}

#[test]
fn a_session_never_returns_to_an_earlier_state() {
    let requests = [SessionState::Resource, SessionState::Setup, SessionState::Play, SessionState::Setup, SessionState::Negotiating];
    assert_eq!(states_after(session(), &requests), (SessionState::Play, 3));
}

#[test]
fn a_closed_session_keeps_its_state() {
    let mut session = session();
    session.close(None);
    assert_eq!(states_after(session, &[SessionState::Resource, SessionState::Play]), (SessionState::Negotiating, 0));
}
