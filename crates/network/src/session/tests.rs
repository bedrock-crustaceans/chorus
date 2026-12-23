use super::*;
use crate::login::login_config;
use crate::protocol::ProtoVersionPackets;
use crate::protocol::codec::Packet;
use bedrock::protocol::v662::packets::RequestChunkRadiusPacket;
use chorus_core::config::{NetworkConfig, ServerConfig};
use std::time::Duration;

const MAX_BATCH: usize = 1024;

#[test]
fn chat_windows_expire_at_the_boundary() {
    let mut session = session();
    let now = Instant::now();
    for i in 0..5 {
        assert!(session.allow_chat(&format!("Hi{i}"), now));
    }
    assert!(!session.allow_chat("next", now + Duration::from_millis(2999)));
    assert!(session.allow_chat("next", now + Duration::from_secs(3)));
    assert!(!session.allow_chat(" HI0 ", now + Duration::from_millis(4999)));
    assert!(session.allow_chat("hi0", now + Duration::from_secs(5)));
    assert!(session.allow_chat("hi1", now + Duration::from_millis(5001)));
}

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
