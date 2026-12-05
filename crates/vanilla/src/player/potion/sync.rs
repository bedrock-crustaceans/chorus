use crate::actor::net::send_to_viewers;
use crate::actor::viewers::{ActorShown, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::potion::{CloudRadiusChanged, PotionCloud, Potions};
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;

type AddActorPacket = <BedrockProtocol as ProtoVersionPackets>::AddActorPacket;
type SetActorDataPacket = <BedrockProtocol as ProtoVersionPackets>::SetActorDataPacket;

const POTION_FILE: &str = include_str!("potions.json");

const DRINK_SOUND: &str = "bottle.empty";

pub fn vanilla_potions() -> Potions {
    let potions: Potions = serde_json::from_str(POTION_FILE).expect("potions.json is valid");
    Potions { drink_sound: DRINK_SOUND, ..potions }
}

fn radius_item(cloud: &PotionCloud) -> DataItem<BedrockProtocol> {
    DataItem {
        data_item_id: ActorDataIDs::DataRadius,
        data_item_type: DataItemType::Float(cloud.radius),
    }
}

fn no_properties() -> PropertySyncData {
    PropertySyncData {
        int_entries_list: Vec::new(),
        float_entries_list: Vec::new(),
    }
}

pub fn send_cloud_spawns(mut reader: MessageReader<ActorShown>, clouds: Query<(&PotionCloud, &ActorId, &Transform)>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((cloud, actor, transform)), Ok(mut session)) = (clouds.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let position = transform.position;
        session.send(BedrockProtocol::AddActorPacket(
            AddActorPacket {
                target_actor_id: ActorUniqueID(actor.unique_id),
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_type: cloud.rules.actor.clone(),
                position: (position.x, position.y, position.z),
                velocity: (0.0, 0.0, 0.0),
                rotation: (0.0, 0.0),
                y_head_rotation: 0.0,
                y_body_rotation: 0.0,
                attributes: Vec::new(),
                actor_data: vec![
                    radius_item(cloud),
                    DataItem {
                        data_item_id: ActorDataIDs::AuxValueData,
                        data_item_type: DataItemType::Short(cloud.meta as i16),
                    },
                ],
                synced_properties: no_properties(),
                actor_links: Vec::new(),
                passenger_of_block_data: None,
            }
            .into(),
        ));
    }
}

pub fn send_cloud_radius(mut reader: MessageReader<CloudRadiusChanged>, clouds: Query<(&PotionCloud, &ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for changed in reader.read() {
        let Ok((cloud, actor, viewers)) = clouds.get(changed.cloud) else { continue };
        let packet = BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![radius_item(cloud)],
                synced_properties: no_properties(),
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::effect::EffectKind;

    #[test]
    fn every_vanilla_potion_names_known_effects() {
        let potions = vanilla_potions();
        assert_eq!(potions.meta_of("strong_turtle_master"), Some(39));
        assert_eq!(potions.meta_of("freezing"), Some(47));
        assert_eq!(potions.meta_of("long_freezing"), Some(48));
        assert_eq!(potions.get(47).map(|potion| potion.effects[0].duration), Some(900));
        assert_eq!(potions.get(48).map(|potion| potion.effects[0].duration), Some(1800));
        for potion in potions.potions.values() {
            for effect in &potion.effects {
                assert!(EffectKind::from_name(&effect.effect).is_some(), "{}", effect.effect);
            }
        }
    }

    #[test]
    fn drinking_a_potion_plays_the_empty_bottle_sound() {
        assert_eq!(vanilla_potions().drink_sound, "bottle.empty");
    }

    #[test]
    fn every_potion_effect_has_a_colour_from_the_new_palette() {
        let potions = vanilla_potions();
        assert_eq!(potions.colours["speed"], 0x33EBFF);
        assert_eq!(potions.colours["freezing"], 0x9FFFFF);
        for potion in potions.potions.values() {
            for effect in &potion.effects {
                assert!(potions.colours.contains_key(&effect.effect), "{}", effect.effect);
            }
        }
    }
}
