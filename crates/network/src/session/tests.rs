use super::*;
use crate::login::login_config;
use crate::protocol::ProtoVersionPackets;
use crate::protocol::codec::Packet;
use bedrock::network::codec::{join_batch, split_batch};
use bedrock::protocol::v662::enums::TextProcessingEventOrigin;
use bedrock::protocol::v662::packets::RequestChunkRadiusPacket;
use bedrock::protocol::v662::types::{InventoryTransaction, ItemUseTransactionWithActions};
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2168::enums::NewInteractionModel;
use bedrock::protocol::v2168::types::NetworkItemStackDescriptorV2;
use bedrock::protocol::v2193::packets::player_auth_input_packet::PerformItemStackRequestData;
use bedrock::protocol::v2193::packets::{ClientPlayMode, PlayerAuthInputPacket};
use bedrock::protocol::v2193::types::ItemUseTransactionData;
use bedrock::protocol::v2259::enums::{InputMode, ItemStackRequestActionType};
use bevy_ecs::message::Messages;
use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use chorus_core::config::{LimitAction, NetworkConfig, PacketRateConfig, ServerConfig};
use chorus_core::nbt;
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
fn a_packet_type_with_the_ignore_action_drops_the_excess() {
    let mut session = session();
    let rate = PacketRateConfig {
        per_second: 5,
        burst: 30,
        action: Some(LimitAction::Ignore),
    };
    session.limits.packets.insert("RequestChunkRadiusPacket".to_owned(), rate);
    let start = Instant::now();

    assert_eq!(session.receive(radius_batch(40, None), MAX_BATCH, start).len(), 30);
    assert!(session.receive(radius_batch(1, None), MAX_BATCH, start).is_empty());
    assert_eq!(session.receive(radius_batch(10, None), MAX_BATCH, start + Duration::from_secs(1)).len(), 5);
    assert!(!session.is_closed());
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

fn with_broken_packets(good: usize, broken: usize) -> Vec<u8> {
    let batch = radius_batch(1, None);
    let frame = split_batch(&batch).unwrap()[0].to_vec();
    let truncated = frame[..frame.len() - 1].to_vec();
    let mut frames = vec![truncated; broken];
    frames.extend(vec![frame; good]);
    join_batch(&frames)
}

#[test]
fn an_undecodable_packet_does_not_take_its_batch_with_it() {
    let mut session = session();
    assert_eq!(session.receive(with_broken_packets(2, 1), MAX_BATCH, Instant::now()).len(), 2);
    assert!(!session.is_closed());
}

#[test]
fn undecodable_packets_count_against_the_budget() {
    let burst = NetworkConfig::default().limits.login.packet_burst as usize;
    let mut session = session();
    session.receive(with_broken_packets(0, burst + 1), usize::MAX, Instant::now());
    assert!(session.is_closed());
}

fn input_using_item(user_data_buffer: Vec<u8>) -> BedrockProtocol {
    BedrockProtocol::PlayerAuthInputPacket(
        PlayerAuthInputPacket {
            player_rotation: (0.0, 0.0),
            player_position: (1.0, 2.0, 3.0),
            move_vector: (0.0, 1.0),
            player_head_rotation: 0.0,
            input_data: vec![],
            input_mode: InputMode::Mouse,
            play_mode: ClientPlayMode::Normal,
            new_interaction_model: NewInteractionModel::Crosshair,
            interact_rotation: (0.0, 0.0),
            client_tick: 7,
            pos_delta: (0.0, 0.0, 0.0),
            item_use_transaction: Some(ItemUseTransactionWithActions {
                legacy_request_id: 0,
                legacy_set_item_slots: None,
                actions: InventoryTransaction { action: vec![] },
                item_use: ItemUseTransactionData {
                    action_type: 0,
                    trigger_type: 0,
                    block_position: NetworkBlockPosition { x: 0, y: 0, z: 0 },
                    block_face: 0,
                    hotbar_slot: 0,
                    hand: 0,
                    held_item: NetworkItemStackDescriptorV2 {
                        id: 1,
                        stack_size: 1,
                        aux_value: 0,
                        net_id: None,
                        block_runtime_id: 0,
                        user_data_buffer,
                    },
                    player_position: (1.0, 2.0, 3.0),
                    click_position: (0.0, 0.0, 0.0),
                    block_runtime_id: 0,
                    client_prediction: 0,
                    client_cooldown_state: 0,
                },
            }),
            item_stack_request: Some(PerformItemStackRequestData {
                client_request_id: -1,
                actions: vec![ItemStackRequestActionType::CraftCreative {
                    creative_item_network_id: 1,
                    number_of_requested_crafts: 1,
                }],
                strings_to_filter: vec![],
                strings_to_filter_origin: TextProcessingEventOrigin::Unknown,
            }),
            player_block_actions: None,
            vehicle_rotation: None,
            client_predicted_vehicle: None,
            analog_move_vector: (0.0, 0.0),
            camera_orientation: (1.0, 0.0, 0.0),
            raw_move_vector: (0.0, 0.0),
        }
        .into(),
    )
}

#[test]
fn an_oversized_item_is_cut_from_player_input_without_losing_the_movement() {
    for (len, keeps_item_use) in [(nbt::MAX_BYTES, true), (nbt::MAX_BYTES + 1, false)] {
        let batch = version::encode(&[input_using_item(vec![0; len])], &mut None, None, None).unwrap();
        let packets = session().receive(batch, 2 * nbt::MAX_BYTES, Instant::now());

        let [BedrockProtocol::PlayerAuthInputPacket(input)] = packets.as_slice() else {
            panic!("the input packet was dropped");
        };
        assert_eq!(input.player_position, (1.0, 2.0, 3.0));
        assert_eq!(input.client_tick, 7);
        assert_eq!(input.item_use_transaction.is_some(), keeps_item_use);
        assert!(input.item_stack_request.is_some());
    }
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
