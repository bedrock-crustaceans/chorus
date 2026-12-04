use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_data::enchantment;
use crate::level::DimensionId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::combat::{AttackOutcome, AttackedMessage, MagicCriticalEnchantments};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, DamageSource, Dead, DeathAnnouncedMessage, Health, HealthChangedMessage, PlayerRespawnedMessage, PlayerVanishedMessage, RespawnPointFoundMessage};
use crate::vanilla::actor::send_to_viewers;
use crate::vanilla::chat::translated_text;
use crate::world::bed::NOT_VALID;
use bedrock::protocol::v662::enums::PlayerRespawnState;
use bedrock::protocol::v662::packets::{DeathInfoPacket, RespawnPacket};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v975::enums::ActorEvent;
use bedrock::protocol::v1001::packets::LevelSoundEventPacket;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Has, Query, Without};
use glam::Vec3;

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

fn actor_event_packet(actor: &ActorId, event: ActorEvent, data: i32) -> BedrockProtocol {
    BedrockProtocol::ActorEventPacket(
        bedrock::protocol::v975::packets::ActorEventPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            event_id: event,
            data,
            fire_at_position: None,
        }
        .into(),
    )
}

const CRITICAL_HIT_PARTICLES: f32 = 55.0;
const MAGIC_CRITICAL_HIT_PARTICLES: f32 = 15.0;

const SOUND_ATTACK_MISS: &str = "attack.nodamage";
const SOUND_ATTACK_HIT: &str = "attack.strong";
const SOUND_ATTACK_CRITICAL: &str = "attack.critical";
const SOUND_DISAPPEARED: &str = "disappeared";

pub fn magic_enchantments() -> MagicCriticalEnchantments {
    MagicCriticalEnchantments(vec![enchantment::SHARPNESS, enchantment::SMITE, enchantment::BANE_OF_ARTHROPODS])
}

pub fn critical_hit_packet(actor: &ActorId) -> BedrockProtocol {
    animate_packet(actor, AnimatePacketAction::CriticalHit, CRITICAL_HIT_PARTICLES)
}

pub fn magic_critical_hit_packet(actor: &ActorId) -> BedrockProtocol {
    animate_packet(actor, AnimatePacketAction::MagicCriticalHit, MAGIC_CRITICAL_HIT_PARTICLES)
}

fn sound_packet(name: &str, position: Vec3) -> BedrockProtocol {
    BedrockProtocol::LevelSoundEventPacket(
        LevelSoundEventPacket {
            event_name: name.to_string(),
            position: (position.x, position.y, position.z),
            data: -1,
            actor_identifier: ":".to_string(),
            is_baby_mob: false,
            is_global: false,
            entity_unique_id: u64::MAX,
            fire_at_position: None,
        }
        .into(),
    )
}

fn animate_packet(actor: &ActorId, action: AnimatePacketAction, data: f32) -> BedrockProtocol {
    BedrockProtocol::AnimatePacket(
        AnimatePacket {
            action,
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            data,
            swing_source: None,
            hand: 0,
        }
        .into(),
    )
}

type Hurting = (Entity, &'static mut Session, &'static ActorId, &'static DimensionId, &'static Health, Has<Dead>);

fn event_for(dead: bool, source: DamageSource) -> (ActorEvent, i32) {
    if dead { (ActorEvent::Death, 0) } else { (ActorEvent::Hurt, i32::from(source.cause_id())) }
}

pub fn send_damage_events(mut reader: MessageReader<DamageDealtMessage>, mut players: Query<Hurting>, mobs: Query<(&ActorId, &Viewers, Has<Dead>), Without<Session>>) {
    for dealt in reader.read() {
        if let Ok((victim, viewers, dead)) = mobs.get(dealt.entity) {
            let (event, data) = event_for(dead, dealt.source);
            let packet = actor_event_packet(victim, event, data);
            let critical = dealt.critical.then(|| critical_hit_packet(victim));
            for (entity, mut session, ..) in &mut players {
                if session.get_state() != SessionState::Play {
                    continue;
                }
                if viewers.0.contains(&entity) {
                    session.send(packet.clone());
                }
                if let Some(critical) = &critical {
                    session.send(critical.clone());
                }
            }
            continue;
        }
        let Ok((_, _, victim, victim_dimension, _, dead)) = players.get(dealt.entity) else {
            continue;
        };
        let (victim, victim_dimension) = (*victim, victim_dimension.0);
        let (event, data) = event_for(dead, dealt.source);
        let critical = dealt.critical.then(|| critical_hit_packet(&victim));

        for (entity, mut session, actor, dimension, health, _) in &mut players {
            if session.get_state() != SessionState::Play {
                continue;
            }
            if entity == dealt.entity && !dead {
                session.send(health_attribute_packet(actor, health));
            }
            if dimension.0 == victim_dimension {
                session.send(actor_event_packet(&victim, event.clone(), data));
            }
            if let Some(critical) = &critical {
                session.send(critical.clone());
            }
        }
    }
}

pub fn send_attack_effects(mut reader: MessageReader<AttackedMessage>, actors: Query<&ActorId>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
    for attacked in reader.read() {
        if attacked.magic_critical
            && let Ok(target) = actors.get(attacked.target)
        {
            let packet = magic_critical_hit_packet(target);
            for mut session in &mut sessions {
                if session.get_state() == SessionState::Play {
                    session.send(packet.clone());
                }
            }
        }
        let Ok(watching) = viewers.get(attacked.attacker) else { continue };
        let name = match attacked.outcome {
            AttackOutcome::Miss => SOUND_ATTACK_MISS,
            AttackOutcome::Hit => SOUND_ATTACK_HIT,
            AttackOutcome::Critical => SOUND_ATTACK_CRITICAL,
        };
        send_to_viewers(watching, &mut sessions, &sound_packet(name, attacked.position));
    }
}

pub fn send_player_vanishes(mut reader: MessageReader<PlayerVanishedMessage>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
    for vanished in reader.read() {
        let packet = sound_packet(SOUND_DISAPPEARED, vanished.position);
        if let Ok(watching) = viewers.get(vanished.entity) {
            send_to_viewers(watching, &mut sessions, &packet);
        }
        if let Ok(mut session) = sessions.get_mut(vanished.entity)
            && session.get_state() == SessionState::Play
        {
            session.send(packet);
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

pub fn send_respawns(mut reader: MessageReader<PlayerRespawnedMessage>, mut players: Query<(&mut Session, &ActorId, &Health, &Gamemode)>) {
    for respawned in reader.read() {
        let Ok((mut session, actor, health, gamemode)) = players.get_mut(respawned.entity) else {
            continue;
        };
        if respawned.bed_missing {
            session.send(translated_text(NOT_VALID, Vec::new()));
        }
        session.send(health_attribute_packet(actor, health));
        session.send(gamemode.actor_data_packet(actor));
    }
}

fn respawn_packet(actor: &ActorId, eye: Vec3, state: PlayerRespawnState) -> BedrockProtocol {
    BedrockProtocol::RespawnPacket(
        RespawnPacket {
            position: (eye.x, eye.y, eye.z),
            state,
            player_runtime_id: ActorRuntimeID(actor.runtime_id),
        }
        .into(),
    )
}

pub fn send_respawn_points(mut reader: MessageReader<RespawnPointFoundMessage>, mut players: Query<(&mut Session, &ActorId)>) {
    for found in reader.read() {
        if let Ok((mut session, actor)) = players.get_mut(found.entity) {
            session.send(respawn_packet(actor, found.feet + Vec3::Y * PLAYER_EYE_HEIGHT, PlayerRespawnState::ReadyToSpawn));
        }
    }
}

pub fn send_death_info(mut reader: MessageReader<DeathAnnouncedMessage>, mut sessions: Query<(&mut Session, &ActorId, &Health, &Transform)>) {
    for death in reader.read() {
        if let Ok((mut session, actor, health, transform)) = sessions.get_mut(death.entity) {
            session.send(BedrockProtocol::DeathInfoPacket(
                DeathInfoPacket {
                    death_cause_attack_name: death.key.to_string(),
                    death_cause_message_list: death.names.clone(),
                }
                .into(),
            ));
            session.send(health_attribute_packet(actor, health));
            session.send(respawn_packet(actor, transform.position, PlayerRespawnState::SearchingForSpawn));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::NetworkLimitsConfig;
    use crate::network::session::login::LoginConfig;
    use crate::network::transport::SessionId;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bevy_ecs::message::{MessageWriter, Messages};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use std::sync::Arc;

    fn slain() -> Health {
        let mut health = Health::default();
        health.apply(DamageSource::Kill, 100.0, Gamemode::Survival);
        health
    }

    fn spawn_dead_player(world: &mut World) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("player"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let player = world
            .spawn((
                session,
                ActorId { unique_id: 1, runtime_id: 1 },
                DimensionId(0),
                slain(),
                Dead,
                Transform::at(Vec3::new(3.0, 70.0, -5.0)),
            ))
            .id();
        world
            .run_system_once(
                |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChangedMessage>| {
                    for mut session in &mut sessions {
                        session.set_state(SessionState::Play, &mut writer);
                    }
                },
            )
            .unwrap();
        player
    }

    fn kinds(world: &World, player: Entity) -> Vec<&'static str> {
        world
            .get::<Session>(player)
            .unwrap()
            .queued()
            .iter()
            .map(|packet| match packet {
                BedrockProtocol::ActorEventPacket(_) => "event",
                BedrockProtocol::DeathInfoPacket(_) => "death_info",
                BedrockProtocol::UpdateAttributesPacket(_) => "attributes",
                BedrockProtocol::RespawnPacket(_) => "respawn",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn a_lethal_hit_sends_the_death_event_and_info_before_the_zero_health_attribute() {
        let mut world = World::new();
        world.init_resource::<Messages<DamageDealtMessage>>();
        world.init_resource::<Messages<DeathAnnouncedMessage>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChangedMessage>>();
        let player = spawn_dead_player(&mut world);

        let mut dealt = DamageDealtMessage::new(player, 20.0, DamageSource::Fall);
        dealt.lethal = true;
        world.write_message(dealt);
        world.run_system_once(send_damage_events).unwrap();
        assert_eq!(kinds(&world, player), vec!["event"]);

        world.write_message(DeathAnnouncedMessage {
            entity: player,
            key: "death.fell.accident.generic",
            names: vec!["Steve".to_string()],
        });
        world.run_system_once(send_death_info).unwrap();
        assert_eq!(kinds(&world, player), vec!["event", "death_info", "attributes", "respawn"]);

        let queued = world.get::<Session>(player).unwrap().queued();
        let Some(BedrockProtocol::UpdateAttributesPacket(packet)) = queued.get(2) else {
            panic!("health attribute expected after the death info");
        };
        assert_eq!(packet.attribute_list[0].current_value, 0.0);
        let Some(BedrockProtocol::RespawnPacket(respawn)) = queued.last() else {
            panic!("searching respawn state expected last");
        };
        assert!(matches!(respawn.state, PlayerRespawnState::SearchingForSpawn));
        assert_eq!(respawn.position, (3.0, 70.0, -5.0));
    }

    #[test]
    fn the_hurt_event_carries_the_cause_id_including_the_mace_smash() {
        assert_eq!(event_for(false, DamageSource::MaceSmash(Entity::PLACEHOLDER)).1, 34);
        assert_eq!(event_for(false, DamageSource::Fall).1, 5);
        assert_eq!(event_for(true, DamageSource::Fall).1, 0);
    }

    #[test]
    fn a_found_respawn_point_is_offered_as_ready_to_spawn_at_eye_height() {
        let mut world = World::new();
        world.init_resource::<Messages<RespawnPointFoundMessage>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChangedMessage>>();
        let player = spawn_dead_player(&mut world);
        world.write_message(RespawnPointFoundMessage {
            entity: player,
            dimension: 0,
            feet: Vec3::new(0.5, 64.0, 0.5),
        });
        world.run_system_once(send_respawn_points).unwrap();

        let Some(BedrockProtocol::RespawnPacket(packet)) = world.get::<Session>(player).unwrap().queued().last() else {
            panic!("respawn packet expected");
        };
        assert!(matches!(packet.state, PlayerRespawnState::ReadyToSpawn));
        assert_eq!(packet.position, (0.5, 64.0 + PLAYER_EYE_HEIGHT, 0.5));
        assert_eq!(packet.player_runtime_id.0, 1);
    }
}
