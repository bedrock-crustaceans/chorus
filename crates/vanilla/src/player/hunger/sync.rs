use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::hunger::{Hunger, MAX_FOOD, START_SATURATION};
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::AttributeData;
use bedrock::protocol::v729::packets::UpdateAttributesPacket;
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
