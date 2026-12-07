use super::*;
use bedrock::protocol::v2168::enums::PlayerPositionMode;

fn teleports_to(client: &Client, since: u64, eye: Vec3) -> usize {
    client
        .app
        .sent_since(since)
        .filter(|packet| match packet {
            BedrockProtocol::MovePlayerPacket(packet) => {
                matches!(packet.position_mode, PlayerPositionMode::Teleport) && Vec3::new(packet.position.0, packet.position.1, packet.position.2).distance(eye) < 0.01
            }
            _ => false,
        })
        .count()
}

#[test]
fn a_teleport_the_client_never_follows_is_sent_again() {
    let mut client = join(TestApp::predicted_movement());
    client.input(Vec3::ZERO);
    client.step(1);
    let destination = client.position + Vec3::new(0.0, 0.0, 20.0);
    let since = client.app.tick + 1;
    client.command(&format!("/tp {} {} {}", destination.x, destination.y, destination.z));
    client.step(2);
    let eye = destination + Vec3::Y * EYE_HEIGHT;
    assert_eq!(teleports_to(&client, since, eye), 1);
    for _ in 0..45 {
        client.input(Vec3::ZERO);
        client.step(1);
    }
    assert!(teleports_to(&client, since, eye) >= 2, "the teleport was not sent again");
}
