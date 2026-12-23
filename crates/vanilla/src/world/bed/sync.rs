use crate::actor::net::{flags_packet, send_to_viewers};
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::gamemode::Gamemode;
use crate::protocol::BedrockProtocol;
use crate::world::bed::{SleepStateChanged, Sleeper};
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::types::{ActorRuntimeID, DataItem, PropertySyncData};
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;

pub fn send_sleep_state(mut reader: MessageReader<SleepStateChanged>, players: Query<(&ActorId, &Gamemode, &PlayerFlags, Option<&Sleeper>, Option<&Viewers>)>, mut sessions: Query<&mut Session>) {
    for change in reader.read() {
        let Ok((actor, gamemode, flags, sleeper, viewers)) = players.get(change.entity) else {
            continue;
        };
        if !sessions.get(change.entity).is_ok_and(|session| session.get_state() == SessionState::Play) {
            continue;
        }
        match (flags.sleeping, sleeper) {
            (None, _) => {
                let packet = wake_up_packet(actor);
                if let Some(viewers) = viewers {
                    send_to_viewers(viewers, &mut sessions, &packet);
                }
                if let Ok(mut session) = sessions.get_mut(change.entity) {
                    session.send(packet);
                }
            }
            (Some(_), Some(sleeper)) => {
                if let Ok(mut session) = sessions.get_mut(change.entity) {
                    session.send(entered_bed_packet(actor, sleeper));
                }
            }
            (Some(_), None) => {}
        }
        if let Ok(mut session) = sessions.get_mut(change.entity) {
            session.send(flags_packet(actor, gamemode, flags));
        }
    }
}

fn wake_up_packet(actor: &ActorId) -> BedrockProtocol {
    BedrockProtocol::AnimatePacket(
        AnimatePacket {
            action: AnimatePacketAction::WakeUp,
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            data: 0.0,
            swing_source: None,
            hand: 0,
        }
        .into(),
    )
}

fn entered_bed_packet(actor: &ActorId, sleeper: &Sleeper) -> BedrockProtocol {
    let from = sleeper.entered_from;
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: vec![DataItem {
                data_item_id: ActorDataIDs::BedEnterPosition,
                data_item_type: DataItemType::Vec3((from.x, from.y, from.z)),
            }],
            synced_properties: PropertySyncData {
                int_entries_list: vec![],
                float_entries_list: vec![],
            },
            tick: 0,
        }
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::NetworkLimitsConfig;
    use crate::level::DimensionId;
    use crate::network::session::login::LoginConfig;
    use crate::network::transport::SessionId;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bevy_ecs::message::{MessageWriter, Messages};
    use bevy_ecs::prelude::{Entity, World};
    use bevy_ecs::system::RunSystemOnce;
    use glam::IVec3;
    use std::sync::Arc;

    fn spawn_player(world: &mut World, id: u64, state: SessionState) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from(id.to_string()),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let entity = world
            .spawn((
                session,
                ActorId { unique_id: id as i64, runtime_id: id },
                Gamemode::Survival,
                PlayerFlags::default(),
                Viewers::default(),
            ))
            .id();
        world
            .run_system_once(
                move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(state.clone(), &mut writer);
                },
            )
            .unwrap();
        entity
    }

    fn wake_ups(world: &World, entity: Entity) -> Vec<u64> {
        world
            .get::<Session>(entity)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::AnimatePacket(animate) if matches!(animate.action, AnimatePacketAction::WakeUp) => Some(animate.target_runtime_id.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn waking_up_broadcasts_wake_up_to_the_sleeper_and_viewers_only() {
        let mut world = World::new();
        world.init_resource::<Messages<SleepStateChanged>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let viewer = spawn_player(&mut world, 1, SessionState::Play);
        let outsider = spawn_player(&mut world, 2, SessionState::Play);
        let sleeper = spawn_player(&mut world, 3, SessionState::Play);
        world.get_mut::<Viewers>(sleeper).unwrap().0.insert(viewer);

        world.write_message(SleepStateChanged { entity: sleeper });
        world.run_system_once(send_sleep_state).unwrap();

        assert_eq!(wake_ups(&world, sleeper), vec![3]);
        assert_eq!(wake_ups(&world, viewer), vec![3]);
        assert!(wake_ups(&world, outsider).is_empty());
    }

    #[test]
    fn entering_bed_and_non_play_sessions_do_not_broadcast_wake_up() {
        let mut world = World::new();
        world.init_resource::<Messages<SleepStateChanged>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let viewer = spawn_player(&mut world, 1, SessionState::Play);
        let entering = spawn_player(&mut world, 2, SessionState::Play);
        world.get_mut::<Viewers>(entering).unwrap().0.insert(viewer);
        world.get_mut::<PlayerFlags>(entering).unwrap().sleeping = Some(IVec3::new(1, 64, 1));
        world.entity_mut(entering).insert(Sleeper {
            dimension: DimensionId(0),
            entered_from: glam::Vec3::new(0.0, 64.0, 0.0),
            ticks: 0,
        });
        let setup = spawn_player(&mut world, 3, SessionState::Setup);
        world.get_mut::<Viewers>(setup).unwrap().0.insert(viewer);

        world.write_message(SleepStateChanged { entity: entering });
        world.write_message(SleepStateChanged { entity: setup });
        world.run_system_once(send_sleep_state).unwrap();

        assert!(wake_ups(&world, entering).is_empty());
        assert!(wake_ups(&world, setup).is_empty());
        assert!(wake_ups(&world, viewer).is_empty());
    }
}
