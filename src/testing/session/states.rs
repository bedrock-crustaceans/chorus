use super::*;
use crate::block_edit::BlockActionRequest;
use crate::network::session::Session;
use crate::player::movement::MovementAbilities;
use crate::player::{Player, PlayerFlags};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Add, On, ResMut, Resource};

#[derive(Resource, Default)]
struct PlayersAdded(usize);

fn stack_finished() -> BedrockProtocol {
    BedrockProtocol::ResourcePackClientResponsePacket(ResourcePackClientResponsePacket::ResourcePackStackFinished.into())
}

fn chunk_radius(chunk_radius: i32) -> BedrockProtocol {
    BedrockProtocol::RequestChunkRadiusPacket(RequestChunkRadiusPacket { chunk_radius, max_chunk_radius: 8 }.into())
}

fn floor_cell() -> IVec3 {
    IVec3::new(2, FLOOR_HEIGHT as i32 - 1, 0)
}

fn break_floor(runtime_id: u64) -> BedrockProtocol {
    let position = floor_cell();
    let block = NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    };
    BedrockProtocol::PlayerActionPacket(
        PlayerActionPacket {
            player_runtime_id: ActorRuntimeID(runtime_id),
            action: PlayerActionType::CreativeDestroyBlock,
            block_position: block.clone(),
            result_pos: block,
            face: UP,
        }
        .into(),
    )
}

fn floor_block(app: &TestApp) -> Option<crate::block::BlockId> {
    levels::dimension(app.world(), DimensionId(0)).and_then(|dimension| dimension.get_block(floor_cell().into(), 0))
}

#[test]
fn a_playing_client_cannot_restart_the_setup() {
    let mut client = join(TestApp::new());
    client.command("/gamemode creative");
    client.step(3);
    client.take_creative("minecraft:stone", 0);
    client.step(2);
    let held = client.held(0);
    assert!(!held.is_empty());

    let since = client.app.tick + 1;
    client.send(stack_finished());
    client.step(3);
    assert_eq!(client.app.session_state(), Some(SessionState::Play));
    assert_eq!(client.held(0), held);
    assert!(!client.app.sent_since(since).any(|packet| matches!(packet, BedrockProtocol::StartGamePacket(_))));
}

#[test]
fn a_playing_client_may_change_its_chunk_radius() {
    let mut client = join(TestApp::new());
    let since = client.app.tick + 1;
    client.send(chunk_radius(2));
    client.step(2);
    let answers: Vec<i32> = client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::ChunkRadiusUpdatedPacket(packet) => Some(packet.chunk_radius),
            _ => None,
        })
        .collect();
    assert_eq!(answers, [2]);
    assert_eq!(client.app.session_state(), Some(SessionState::Play));
}

#[test]
fn a_batch_before_the_login_never_makes_a_player() {
    let mut app = TestApp::before_login();
    app.app.init_resource::<PlayersAdded>().add_observer(|_: On<Add<Player>>, mut added: ResMut<PlayersAdded>| added.0 += 1);
    let before = floor_block(&app);
    assert!(before.is_some());
    for packet in [stack_finished(), chunk_radius(8), break_floor(1)] {
        app.receive(packet);
    }
    app.ticks(3);
    assert_eq!(app.world().resource::<PlayersAdded>().0, 0);
    assert_eq!(app.session_state(), None);
    assert_eq!(floor_block(&app), before);
}

#[test]
fn a_client_in_the_setup_cannot_act_in_the_world() {
    let mut app = TestApp::new();
    app.receive(stack_finished());
    app.ticks(2);
    assert_eq!(app.session_state(), Some(SessionState::Setup));
    app.receive(break_floor(1));
    app.tick();
    assert!(app.world().resource::<Messages<BlockActionRequest>>().is_empty());
}

#[test]
fn packets_of_a_closed_session_are_ignored() {
    let mut client = join(TestApp::new());
    client.command("/gamemode creative");
    client.step(3);
    let before = floor_block(&client.app);
    let session = client.app.session;
    client.app.app.world_mut().get_mut::<Session>(session).expect("session").close(None);
    client.send(break_floor(client.runtime_id));
    client.step(2);
    assert_eq!(client.app.session_state(), None);
    assert_eq!(floor_block(&client.app), before);
}

#[test]
fn a_client_switching_its_chunk_radius_back_and_forth_waits_between_changes() {
    let mut client = join(TestApp::new());
    let since = client.app.tick + 1;
    for radius in [2, 4, 2, 4] {
        client.send(chunk_radius(radius));
        client.step(1);
    }
    let answers = |client: &Client| -> Vec<i32> {
        let packets = client.app.sent_since(since);
        let radius = |packet: &BedrockProtocol| match packet {
            BedrockProtocol::ChunkRadiusUpdatedPacket(packet) => Some(packet.chunk_radius),
            _ => None,
        };
        packets.filter_map(radius).collect()
    };
    assert_eq!(answers(&client), [2, 2]);
    client.step(100);
    assert_eq!(answers(&client), [2, 2, 4]);
}

#[test]
fn gliding_needs_an_elytra_when_the_client_asks_with_an_action() {
    let mut client = join(TestApp::new());
    client.action(PlayerActionType::StartGliding, IVec3::ZERO, UP);
    client.step(1);
    let player = client.app.session;
    assert!(!client.app.world().get::<PlayerFlags>(player).unwrap().gliding);
    client.app.app.world_mut().get_mut::<MovementAbilities>(player).unwrap().can_glide = true;
    client.action(PlayerActionType::StartGliding, IVec3::ZERO, UP);
    client.step(1);
    assert!(client.app.world().get::<PlayerFlags>(player).unwrap().gliding);
}
