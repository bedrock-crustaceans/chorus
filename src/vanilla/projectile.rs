use crate::actor::projectile::{Launcher, Projectile, ProjectileDefinition, Projectiles};
use crate::actor::viewers::ActorShown;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::types::{ActorRuntimeID, ActorUniqueID, DataItem, PropertySyncData};
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;
use serde::Deserialize;
use std::collections::HashMap;

type AddActorPacket = <BedrockProtocol as ProtoVersionPackets>::AddActorPacket;

const PROJECTILE_FILE: &str = include_str!("projectiles.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectileFile {
    definitions: HashMap<String, ProjectileDefinition>,
    launchers: HashMap<String, Launcher>,
}

pub fn vanilla_projectiles() -> Projectiles {
    let file: ProjectileFile = serde_json::from_str(PROJECTILE_FILE).expect("projectiles.json is valid");
    Projectiles {
        definitions: file.definitions,
        launchers: file.launchers,
        motions: HashMap::new(),
    }
}

fn spawn_packet(projectile: &Projectile, actor: &ActorId, transform: &Transform, owner: Option<i64>) -> BedrockProtocol {
    let (position, velocity, rotation) = (transform.position, transform.velocity, transform.rotation);
    let mut actor_data = Vec::new();
    if let Some(owner) = owner {
        actor_data.push(DataItem {
            data_item_id: ActorDataIDs::Owner,
            data_item_type: DataItemType::Int64(owner),
        });
    }
    if projectile.item.meta != 0 {
        actor_data.push(DataItem {
            data_item_id: ActorDataIDs::AuxValueData,
            data_item_type: DataItemType::Short(projectile.item.meta as i16),
        });
    }
    BedrockProtocol::AddActorPacket(
        AddActorPacket {
            target_actor_id: ActorUniqueID(actor.unique_id),
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_type: projectile.identifier.clone(),
            position: (position.x, position.y, position.z),
            velocity: (velocity.x, velocity.y, velocity.z),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            y_body_rotation: rotation.y,
            attributes: Vec::new(),
            actor_data,
            synced_properties: PropertySyncData {
                int_entries_list: Vec::new(),
                float_entries_list: Vec::new(),
            },
            actor_links: Vec::new(),
            passenger_of_block_data: None,
        }
        .into(),
    )
}

pub fn send_projectile_spawns(mut reader: MessageReader<ActorShown>, projectiles: Query<(&Projectile, &ActorId, &Transform)>, owners: Query<&ActorId>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((projectile, actor, transform)), Ok(mut session)) = (projectiles.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let owner = projectile.owner.and_then(|owner| owners.get(owner).ok()).map(|owner| owner.unique_id);
        session.send(spawn_packet(projectile, actor, transform, owner));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vanilla_launcher_fires_a_defined_projectile() {
        let projectiles = vanilla_projectiles();
        assert!(!projectiles.launchers.is_empty());
        for (item, launcher) in &projectiles.launchers {
            assert!(projectiles.definitions.contains_key(&launcher.projectile), "{item}");
        }
        assert!(projectiles.definitions.contains_key("minecraft:wind_charge_projectile"));
    }
}
