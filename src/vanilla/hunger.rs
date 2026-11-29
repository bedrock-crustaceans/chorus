use crate::entity::components::actor_id::ActorId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::experience::{EXPERIENCE_ATTRIBUTE, Experience, LEVEL_ATTRIBUTE, MAX_LEVEL};
use crate::player::hunger::{Hunger, MAX_FOOD, START_SATURATION};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bevy_ecs::prelude::{Query, With};

fn hunger_attribute_packet(actor: &ActorId, hunger: &Hunger) -> BedrockProtocol {
    let attribute = |name: &str, max: f32, value: f32, default: f32| AttributeData {
        min_value: 0.0,
        max_value: max,
        current_value: value,
        default_min: 0.0,
        default_max: max,
        default_value: default,
        attribute_name: name.to_string(),
        attribute_modifiers: vec![],
    };

    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![
                attribute("minecraft:player.hunger", MAX_FOOD, hunger.food, MAX_FOOD),
                attribute("minecraft:player.saturation", MAX_FOOD, hunger.saturation, START_SATURATION),
                attribute("minecraft:player.exhaustion", 5.0, hunger.exhaustion, 0.0),
            ],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn sync_hunger(mut players: Query<(&mut Hunger, &mut Session, &ActorId), With<Player>>) {
    for (mut hunger, mut session, actor) in &mut players {
        if session.get_state() == SessionState::Play && hunger.take_dirty() {
            session.send(hunger_attribute_packet(actor, &hunger));
        }
    }
}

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
