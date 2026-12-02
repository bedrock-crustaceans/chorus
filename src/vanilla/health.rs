use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, Dead, DeathAnnouncedMessage, Health, HealthChangedMessage, PlayerRespawnedMessage};
use crate::vanilla::chat::translated_text;
use crate::world::bed::NOT_VALID;
use bedrock::protocol::v662::enums::PlayerRespawnState;
use bedrock::protocol::v662::packets::{DeathInfoPacket, RespawnPacket};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v975::enums::ActorEvent;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Has, Query, Without};

const HEALTH_ATTRIBUTE: &str = "minecraft:health";
const ABSORPTION_ATTRIBUTE: &str = "minecraft:absorption";

pub fn health_attribute_packet(actor: &ActorId, health: &Health) -> BedrockProtocol {
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![
                AttributeData {
                    min_value: 0.0,
                    max_value: health.max(),
                    current_value: health.current(),
                    default_min: 0.0,
                    default_max: health.max(),
                    default_value: health.max(),
                    attribute_name: HEALTH_ATTRIBUTE.to_string(),
                    attribute_modifiers: vec![],
                },
                AttributeData {
                    min_value: 0.0,
                    max_value: f32::MAX,
                    current_value: health.absorption(),
                    default_min: 0.0,
                    default_max: f32::MAX,
                    default_value: 0.0,
                    attribute_name: ABSORPTION_ATTRIBUTE.to_string(),
                    attribute_modifiers: vec![],
                },
            ],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

fn actor_event_packet(actor: &ActorId, event: ActorEvent) -> BedrockProtocol {
    BedrockProtocol::ActorEventPacket(
        bedrock::protocol::v975::packets::ActorEventPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            event_id: event,
            data: 0,
            fire_at_position: None,
        }
        .into(),
    )
}

const CRITICAL_HIT_PARTICLES: f32 = 55.0;

pub fn critical_hit_packet(actor: &ActorId) -> BedrockProtocol {
    BedrockProtocol::AnimatePacket(
        AnimatePacket {
            action: AnimatePacketAction::CriticalHit,
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            data: CRITICAL_HIT_PARTICLES,
            swing_source: None,
            hand: 0,
        }
        .into(),
    )
}

type Hurting = (Entity, &'static mut Session, &'static ActorId, &'static DimensionId, &'static Health, Has<Dead>);

pub fn send_damage_events(mut reader: MessageReader<DamageDealtMessage>, mut players: Query<Hurting>, mobs: Query<(&ActorId, &Viewers, Has<Dead>), Without<Session>>) {
    for dealt in reader.read() {
        if let Ok((victim, viewers, dead)) = mobs.get(dealt.entity) {
            let packet = actor_event_packet(victim, if dead { ActorEvent::Death } else { ActorEvent::Hurt });
            let critical = dealt.critical.then(|| critical_hit_packet(victim));
            for (entity, mut session, ..) in &mut players {
                if viewers.0.contains(&entity) && session.get_state() == SessionState::Play {
                    session.send(packet.clone());
                    if let Some(critical) = &critical {
                        session.send(critical.clone());
                    }
                }
            }
            continue;
        }
        let Ok((_, _, victim, victim_dimension, _, dead)) = players.get(dealt.entity) else {
            continue;
        };
        let (victim, victim_dimension) = (*victim, victim_dimension.0);
        let event = if dead { ActorEvent::Death } else { ActorEvent::Hurt };
        let critical = dealt.critical.then(|| critical_hit_packet(&victim));

        for (entity, mut session, actor, dimension, health, _) in &mut players {
            if session.get_state() != SessionState::Play {
                continue;
            }
            if entity == dealt.entity {
                session.send(health_attribute_packet(actor, health));
            }
            if dimension.0 == victim_dimension {
                session.send(actor_event_packet(&victim, event.clone()));
                if let Some(critical) = &critical {
                    session.send(critical.clone());
                }
            }
        }
    }
}

pub fn send_health_changes(mut reader: MessageReader<HealthChangedMessage>, mut players: Query<(&mut Session, &ActorId, &Health)>) {
    for changed in reader.read() {
        let Ok((mut session, actor, health)) = players.get_mut(changed.entity) else {
            continue;
        };
        if session.get_state() == SessionState::Play {
            session.send(health_attribute_packet(actor, health));
        }
    }
}

pub fn send_respawns(mut reader: MessageReader<PlayerRespawnedMessage>, mut players: Query<(&mut Session, &ActorId, &Health, &Gamemode, &Transform)>) {
    for respawned in reader.read() {
        let Ok((mut session, actor, health, gamemode, transform)) = players.get_mut(respawned.entity) else {
            continue;
        };
        if respawned.bed_missing {
            session.send(translated_text(NOT_VALID, Vec::new()));
        }
        session.send(health_attribute_packet(actor, health));
        session.send(gamemode.actor_data_packet(actor));
        session.send(BedrockProtocol::RespawnPacket(
            RespawnPacket {
                position: (transform.position.x, transform.position.y, transform.position.z),
                state: PlayerRespawnState::ReadyToSpawn,
                player_runtime_id: ActorRuntimeID(actor.runtime_id),
            }
            .into(),
        ));
    }
}

pub fn send_death_info(mut reader: MessageReader<DeathAnnouncedMessage>, mut sessions: Query<&mut Session>) {
    for death in reader.read() {
        if let Ok(mut session) = sessions.get_mut(death.entity) {
            session.send(BedrockProtocol::DeathInfoPacket(
                DeathInfoPacket {
                    death_cause_attack_name: death.key.to_string(),
                    death_cause_message_list: death.names.clone(),
                }
                .into(),
            ));
        }
    }
}
