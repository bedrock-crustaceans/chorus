use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::experience::{EXPERIENCE_ATTRIBUTE, Experience, LEVEL_ATTRIBUTE, MAX_LEVEL};
use crate::protocol::BedrockProtocol;
use crate::server::ServerState;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::AttributeData;
use bedrock::protocol::v729::packets::UpdateAttributesPacket;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Query, Res, With};

pub(crate) fn experience_attributes(experience: &Experience) -> Vec<AttributeData<BedrockProtocol>> {
    let attribute = |name: &str, max: f32, value: f32| AttributeData {
        min_value: 0.0,
        max_value: max,
        current_value: value,
        default_min: 0.0,
        default_max: max,
        default_value: 0.0,
        attribute_name: name.to_string(),
        attribute_modifiers: vec![],
    };
    vec![
        attribute(LEVEL_ATTRIBUTE, MAX_LEVEL as f32, experience.level() as f32),
        attribute(EXPERIENCE_ATTRIBUTE, 1.0, experience.progress()),
    ]
}

fn experience_packet(actor: &ActorId, experience: &Experience) -> BedrockProtocol {
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: experience_attributes(experience),
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn sync_experience(mut players: Query<(&mut Experience, &mut Session, &ActorId), With<Player>>) {
    for (mut experience, mut session, actor) in &mut players {
        if session.get_state() == SessionState::Play && experience.take_dirty() {
            session.send(experience_packet(actor, &experience));
        }
    }
}

const SOUND_LEVEL_UP: &str = "levelup";
const MAX_LEVEL_UP_PITCH_LEVEL: f32 = 30.0;
const LEVEL_UP_PITCH_SCALE: f32 = 0.75;
const SERIALIZED_PERCENTAGE_SCALE: f32 = 16777215.0;

fn level_up_data(level: i32) -> i32 {
    ((level as f32 / MAX_LEVEL_UP_PITCH_LEVEL).min(1.0) * LEVEL_UP_PITCH_SCALE * SERIALIZED_PERCENTAGE_SCALE) as i32
}

pub fn play_level_ups(state: Res<ServerState>, mut players: Query<(&mut Experience, &Transform, &DimensionId), With<Player>>, mut sounds: MessageWriter<LevelSoundRequest>) {
    for (mut experience, transform, dimension) in &mut players {
        if let Some(level) = experience.take_level_up(state.tick()) {
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name: SOUND_LEVEL_UP.into(),
                position: transform.position,
                data: level_up_data(level),
                source: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_up_pitch_data_rises_with_the_level_until_thirty() {
        assert_eq!(level_up_data(5), 2097151);
        assert_eq!(level_up_data(30), 12582911);
        assert_eq!(level_up_data(100), 12582911);
    }
}
