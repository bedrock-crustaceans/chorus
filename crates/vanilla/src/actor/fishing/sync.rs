use crate::actor::fishing::{FishingHook, HookEvent, HookEventOccurred};
use crate::actor::net::send_to_viewers;
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v975::enums::ActorEvent;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Component, Entity, Query};

type ActorEventPacket = <BedrockProtocol as ProtoVersionPackets>::ActorEventPacket;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SentHookData {
    target: Option<Entity>,
    fish_x: f32,
    fish_z: f32,
    fish_angle: f32,
}

pub fn hook_data(hook: &FishingHook, target_unique_id: i64) -> Vec<DataItem<BedrockProtocol>> {
    let item = |id, value| DataItem {
        data_item_id: id,
        data_item_type: value,
    };
    vec![
        item(ActorDataIDs::Target, DataItemType::Int64(target_unique_id)),
        item(ActorDataIDs::FishX, DataItemType::Float(hook.fish_x)),
        item(ActorDataIDs::FishZ, DataItemType::Float(hook.fish_z)),
        item(ActorDataIDs::FishAngle, DataItemType::Float(hook.fish_angle)),
    ]
}

pub fn send_hook_data(hooks: Query<(Entity, &FishingHook, &ActorId, &Viewers, Option<&SentHookData>)>, actors: Query<&ActorId>, mut sessions: Query<&mut Session>, mut commands: Commands) {
    for (entity, hook, actor, viewers, sent) in &hooks {
        let current = SentHookData {
            target: hook.target,
            fish_x: hook.fish_x,
            fish_z: hook.fish_z,
            fish_angle: hook.fish_angle,
        };
        if sent == Some(&current) {
            continue;
        }
        if sent.is_some() || hook.target.is_some() || hook.fish_x != 0.0 || hook.fish_z != 0.0 {
            let target = hook.target.and_then(|target| actors.get(target).ok()).map_or(0, |target| target.unique_id);
            let packet = BedrockProtocol::SetActorDataPacket(
                SetActorDataPacket {
                    target_runtime_id: ActorRuntimeID(actor.runtime_id),
                    actor_data: hook_data(hook, target),
                    synced_properties: PropertySyncData {
                        int_entries_list: vec![],
                        float_entries_list: vec![],
                    },
                    tick: 0,
                }
                .into(),
            );
            send_to_viewers(viewers, &mut sessions, &packet);
        }
        commands.entity(entity).insert(current);
    }
}

pub fn actor_event(event: HookEvent) -> ActorEvent {
    match event {
        HookEvent::FishPosition => ActorEvent::FishhookFishpos,
        HookEvent::BiteTime => ActorEvent::FishhookHooktime,
        HookEvent::Tease => ActorEvent::FishhookTease,
    }
}

pub fn send_hook_events(mut reader: MessageReader<HookEventOccurred>, hooks: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let Ok((actor, viewers)) = hooks.get(message.hook) else { continue };
        let packet = BedrockProtocol::ActorEventPacket(
            ActorEventPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                event_id: actor_event(message.event),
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

    #[test]
    fn the_events_use_the_fishhook_ids_twelve_to_fourteen() {
        assert_eq!(actor_event(HookEvent::FishPosition) as i32, 12);
        assert_eq!(actor_event(HookEvent::BiteTime) as i32, 13);
        assert_eq!(actor_event(HookEvent::Tease) as i32, 14);
    }

    #[test]
    fn the_hook_data_carries_the_target_and_the_fish_offsets() {
        let hook = FishingHook {
            fish_x: 1.5,
            fish_z: -2.0,
            fish_angle: 30.0,
            ..FishingHook::default()
        };
        let data = hook_data(&hook, 9);
        assert_eq!(data.len(), 4);
        assert!(matches!(data[0].data_item_type, DataItemType::Int64(9)));
        assert!(matches!(data[1].data_item_type, DataItemType::Float(value) if value == 1.5));
    }
}
