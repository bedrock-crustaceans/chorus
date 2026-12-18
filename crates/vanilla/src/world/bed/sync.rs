use crate::actor::net::flags_packet;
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

pub fn send_sleep_state(mut reader: MessageReader<SleepStateChanged>, mut players: Query<(&mut Session, &ActorId, &Gamemode, &PlayerFlags, Option<&Sleeper>)>) {
    for change in reader.read() {
        let Ok((mut session, actor, gamemode, flags, sleeper)) = players.get_mut(change.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        match (flags.sleeping, sleeper) {
            (None, _) => session.send(wake_up_packet(actor)),
            (Some(_), Some(sleeper)) => session.send(entered_bed_packet(actor, sleeper)),
            (Some(_), None) => {}
        }
        session.send(flags_packet(actor, gamemode, flags));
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
