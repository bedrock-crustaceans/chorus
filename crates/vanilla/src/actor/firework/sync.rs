use crate::actor::firework::{Rocket, RocketExploded};
use crate::actor::net::send_to_viewers;
use crate::actor::viewers::{ActorShown, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v975::enums::ActorEvent;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;

type AddActorPacket = <BedrockProtocol as ProtoVersionPackets>::AddActorPacket;
type ActorEventPacket = <BedrockProtocol as ProtoVersionPackets>::ActorEventPacket;

const NO_OWNER: i64 = -1;

pub fn rocket_data(rocket: &Rocket, owner: Option<i64>) -> Vec<DataItem<BedrockProtocol>> {
    let item_data = match rocket.item.data.as_ref().and_then(|data| data.extra.clone()) {
        Some(nbtx::Value::Compound(extra)) => extra,
        _ => nbtx::Compound::new(),
    };
    let item = |id, value| DataItem {
        data_item_id: id,
        data_item_type: value,
    };
    vec![
        item(ActorDataIDs::DisplayTileRuntimeId, DataItemType::NBT(nbtx::Value::Compound(item_data))),
        item(ActorDataIDs::DisplayOffset, DataItemType::Vec3((rocket.direction.x, rocket.direction.y, rocket.direction.z))),
        item(ActorDataIDs::CustomDisplay, DataItemType::Int64(owner.unwrap_or(NO_OWNER))),
    ]
}

pub fn send_rocket_spawns(mut reader: MessageReader<ActorShown>, rockets: Query<(&Rocket, &ActorId, &Transform)>, actors: Query<&ActorId>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((rocket, actor, transform)), Ok(mut session)) = (rockets.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let owner = rocket.attached.and_then(|owner| actors.get(owner).ok()).map(|owner| owner.unique_id);
        let (position, velocity, rotation) = (transform.position, transform.velocity, transform.rotation);
        session.send(BedrockProtocol::AddActorPacket(
            AddActorPacket {
                target_actor_id: ActorUniqueID(actor.unique_id),
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_type: rocket.identifier.clone(),
                position: (position.x, position.y, position.z),
                velocity: (velocity.x, velocity.y, velocity.z),
                rotation: (rotation.x, rotation.y),
                y_head_rotation: rotation.y,
                y_body_rotation: rotation.y,
                attributes: Vec::new(),
                actor_data: rocket_data(rocket, owner),
                synced_properties: PropertySyncData {
                    int_entries_list: Vec::new(),
                    float_entries_list: Vec::new(),
                },
                actor_links: Vec::new(),
                passenger_of_block_data: None,
            }
            .into(),
        ));
    }
}

pub fn send_rocket_bursts(mut reader: MessageReader<RocketExploded>, rockets: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for burst in reader.read() {
        let Ok((actor, viewers)) = rockets.get(burst.rocket) else { continue };
        let packet = BedrockProtocol::ActorEventPacket(
            ActorEventPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                event_id: ActorEvent::FireworksExplode,
                data: 0,
                fire_at_position: None,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_stack::ItemStack;
    use glam::Vec3;

    #[test]
    fn the_rocket_data_carries_the_item_tag_the_direction_and_the_attached_owner() {
        let rocket = Rocket {
            identifier: "minecraft:fireworks_rocket".into(),
            item: ItemStack::default(),
            age: 0,
            lifetime: 20,
            direction: Vec3::Y,
            attached: None,
        };
        let data = rocket_data(&rocket, Some(7));
        assert_eq!(data.len(), 3);
        assert!(matches!(data[0].data_item_type, DataItemType::NBT(nbtx::Value::Compound(_))));
        assert!(matches!(data[1].data_item_type, DataItemType::Vec3((0.0, 1.0, 0.0))));
        assert!(matches!(data[2].data_item_type, DataItemType::Int64(7)));
        assert!(matches!(rocket_data(&rocket, None)[2].data_item_type, DataItemType::Int64(-1)));
        assert_eq!(ActorEvent::FireworksExplode as i32, 25);
    }
}
