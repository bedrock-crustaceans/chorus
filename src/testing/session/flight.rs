use super::*;
use crate::player::gamemode::MayFly;
use bedrock::protocol::v776::enums::AbilitiesIndex;
use bedrock::protocol::v776::types::{SerializedAbilitiesLayer, SerializedLayer};

fn abilities_since(client: &Client, since: u64) -> Vec<Vec<SerializedLayer>> {
    client
        .app
        .sent_since(since)
        .filter_map(|packet| match packet {
            BedrockProtocol::UpdateAbilitiesPacket(packet) => Some(packet.data.layers.clone()),
            _ => None,
        })
        .collect()
}

fn base(layers: &[SerializedLayer]) -> &SerializedLayer {
    layers.iter().find(|layer| matches!(layer.serialized_layer, SerializedAbilitiesLayer::Base)).expect("a base layer")
}

fn held(layers: &[SerializedLayer]) -> bool {
    layers.iter().any(|layer| matches!(layer.serialized_layer, SerializedAbilitiesLayer::Spectator))
}

#[test]
fn may_fly_is_sent_when_granted_and_taken_away() {
    let bit = |ability: AbilitiesIndex| 1u32 << ability as u32;
    let mut client = join(TestApp::new());
    let since = client.app.tick + 1;
    let entity = client.app.session;
    client.app.app.world_mut().entity_mut(entity).insert(MayFly { held: true });
    client.step(1);
    let granted = abilities_since(&client, since);
    assert_eq!(granted.len(), 1);
    assert_ne!(base(&granted[0]).ability_values & bit(AbilitiesIndex::MayFly), 0);
    assert_ne!(base(&granted[0]).ability_values & bit(AbilitiesIndex::Flying), 0);
    assert!(held(&granted[0]));

    let since = client.app.tick + 1;
    client.app.app.world_mut().entity_mut(entity).remove::<MayFly>();
    client.step(1);
    let revoked = abilities_since(&client, since);
    assert_eq!(revoked.len(), 1);
    let layer = base(&revoked[0]);
    assert_eq!(layer.ability_values & (bit(AbilitiesIndex::MayFly) | bit(AbilitiesIndex::Flying)), 0);
    assert_ne!(layer.abilities_set & bit(AbilitiesIndex::Flying), 0);
    assert!(!held(&revoked[0]));
}
