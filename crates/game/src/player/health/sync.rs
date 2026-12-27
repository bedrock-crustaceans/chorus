use crate::actor::net::send_to_viewers;
use crate::actor::viewers::Viewers;
use crate::chat::net::raw_text;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_data::enchantment;
use crate::level::DimensionId;
use crate::level::Dimensions;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::combat::{AttackOutcome, Attacked, MagicCriticalEnchantments};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, DamageSource, Dead, DeathAnnounced, Health, HealthChanged, MAX_ABSORPTION, PlayerRespawned, PlayerVanished, RespawnPointFound};
use crate::player::spawn::SpawnPointChanged;
use crate::protocol::BedrockProtocol;
use crate::world::announce::{player_spawn_changed, player_spawn_cleared};
use crate::world::bed::NOT_VALID;
use bedrock::protocol::v662::enums::PlayerRespawnState;
use bedrock::protocol::v662::packets::DeathInfoPacket;
use bedrock::protocol::v662::packets::RespawnPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::AttributeData;
use bedrock::protocol::v729::packets::UpdateAttributesPacket;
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
                    max_value: MAX_ABSORPTION,
                    current_value: health.absorption(),
                    default_min: 0.0,
                    default_max: MAX_ABSORPTION,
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

pub fn send_damage_events(mut reader: MessageReader<DamageDealt>, mut players: Query<Hurting>, mobs: Query<(&ActorId, Has<Dead>), Without<Session>>, viewers: Query<&Viewers>) {
    for dealt in reader.read() {
        if let Ok((victim, dead)) = mobs.get(dealt.entity) {
            let Ok(watching) = viewers.get(dealt.entity) else {
                continue;
            };
            let (event, data) = event_for(dead, dealt.source);
            let packet = actor_event_packet(victim, event, data);
            let critical = dealt.critical.then(|| critical_hit_packet(victim));
            for (entity, mut session, ..) in &mut players {
                if session.get_state() != SessionState::Play || !watching.0.contains(&entity) {
                    continue;
                }
                session.send(packet.clone());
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
        let watching = viewers.get(dealt.entity).ok();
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
            if let Some(critical) = &critical
                && (entity == dealt.entity || watching.is_some_and(|viewers| viewers.0.contains(&entity)))
            {
                session.send(critical.clone());
            }
        }
    }
}

pub fn send_attack_effects(mut reader: MessageReader<Attacked>, actors: Query<&ActorId>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
    for attacked in reader.read() {
        if attacked.magic_critical
            && let Ok(target) = actors.get(attacked.target)
        {
            let packet = magic_critical_hit_packet(target);
            if let Ok(watching) = viewers.get(attacked.target) {
                send_to_viewers(watching, &mut sessions, &packet);
            }
            if let Ok(mut session) = sessions.get_mut(attacked.target)
                && session.get_state() == SessionState::Play
            {
                session.send(packet);
            }
        }
        let Ok(watching) = viewers.get(attacked.attacker) else { continue };
        let name = match attacked.outcome {
            AttackOutcome::Miss => SOUND_ATTACK_MISS,
            AttackOutcome::Hit => SOUND_ATTACK_HIT,
            AttackOutcome::Critical => SOUND_ATTACK_CRITICAL,
        };
        let packet = sound_packet(name, attacked.position);
        send_to_viewers(watching, &mut sessions, &packet);
        if let Ok(mut session) = sessions.get_mut(attacked.attacker)
            && session.get_state() == SessionState::Play
        {
            session.send(packet);
        }
    }
}

pub fn send_player_vanishes(mut reader: MessageReader<PlayerVanished>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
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

pub fn send_health_changes(mut reader: MessageReader<HealthChanged>, mut players: Query<(&mut Session, &ActorId, &Health)>) {
    for changed in reader.read() {
        let Ok((mut session, actor, health)) = players.get_mut(changed.entity) else {
            continue;
        };
        if session.get_state() == SessionState::Play {
            session.send(health_attribute_packet(actor, health));
        }
    }
}

pub fn send_respawns(mut reader: MessageReader<PlayerRespawned>, mut players: Query<(&mut Session, &ActorId, &Health, &Gamemode)>) {
    for respawned in reader.read() {
        let Ok((mut session, actor, health, gamemode)) = players.get_mut(respawned.entity) else {
            continue;
        };
        if respawned.bed_missing {
            session.send(player_spawn_cleared());
            session.send(raw_text(&serde_json::json!({ "rawtext": [{ "translate": NOT_VALID }] })));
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

pub fn send_spawn_point_changes(mut reader: MessageReader<SpawnPointChanged>, level: Dimensions, mut sessions: Query<&mut Session>) {
    for change in reader.read() {
        if let Ok(mut session) = sessions.get_mut(change.entity) {
            session.send(player_spawn_changed(&level, change.position, change.dimension));
        }
    }
}

pub fn send_respawn_points(mut reader: MessageReader<RespawnPointFound>, mut players: Query<(&mut Session, &ActorId)>) {
    for found in reader.read() {
        if let Ok((mut session, actor)) = players.get_mut(found.entity) {
            session.send(respawn_packet(actor, found.feet + Vec3::Y * PLAYER_EYE_HEIGHT, PlayerRespawnState::ReadyToSpawn));
        }
    }
}

pub fn send_death_info(mut reader: MessageReader<DeathAnnounced>, mut sessions: Query<(&mut Session, &ActorId, &Health, &Transform)>) {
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
            .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                for mut session in &mut sessions {
                    session.set_state(SessionState::Play, &mut writer);
                }
            })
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
        world.init_resource::<Messages<DamageDealt>>();
        world.init_resource::<Messages<DeathAnnounced>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let player = spawn_dead_player(&mut world);

        let mut dealt = DamageDealt::new(player, 20.0, DamageSource::Fall);
        dealt.lethal = true;
        world.write_message(dealt);
        world.run_system_once(send_damage_events).unwrap();
        assert_eq!(kinds(&world, player), vec!["event"]);

        world.write_message(DeathAnnounced {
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
        world.init_resource::<Messages<RespawnPointFound>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let player = spawn_dead_player(&mut world);
        world.write_message(RespawnPointFound {
            entity: player,
            dimension: DimensionId(0),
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

    fn spawn_playing_player(world: &mut World, id: u64) -> Entity {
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
                DimensionId(0),
                Health::default(),
                Transform::at(Vec3::ZERO),
                Viewers::default(),
            ))
            .id();
        world
            .run_system_once(
                move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
                },
            )
            .unwrap();
        entity
    }

    fn animations(world: &World, entity: Entity) -> Vec<(u64, i8)> {
        world
            .get::<Session>(entity)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::AnimatePacket(animate) => Some((animate.target_runtime_id.0, animate.action.clone() as i8)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn critical_hit_animations_go_only_to_viewers_and_player_victims() {
        let mut world = World::new();
        world.init_resource::<Messages<DamageDealt>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let viewer = spawn_playing_player(&mut world, 1);
        let outsider = spawn_playing_player(&mut world, 2);
        let victim = spawn_playing_player(&mut world, 3);
        world.get_mut::<Viewers>(victim).unwrap().0.insert(viewer);
        let mob = world.spawn((ActorId { unique_id: 4, runtime_id: 4 }, Viewers([viewer].into_iter().collect()))).id();

        let mut player_hit = DamageDealt::new(victim, 4.0, DamageSource::Player(viewer));
        player_hit.critical = true;
        let mut mob_hit = DamageDealt::new(mob, 4.0, DamageSource::Player(viewer));
        mob_hit.critical = true;
        world.write_message(player_hit);
        world.write_message(mob_hit);
        world.run_system_once(send_damage_events).unwrap();

        let crit = AnimatePacketAction::CriticalHit as i8;
        assert_eq!(animations(&world, viewer), vec![(3, crit), (4, crit)]);
        assert_eq!(animations(&world, victim), vec![(3, crit)]);
        assert!(animations(&world, outsider).is_empty());
    }

    #[test]
    fn magic_critical_hit_animations_go_only_to_target_viewers_and_player_targets() {
        let mut world = World::new();
        world.init_resource::<Messages<Attacked>>();
        world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
        let attacker = spawn_playing_player(&mut world, 1);
        let viewer = spawn_playing_player(&mut world, 2);
        let outsider = spawn_playing_player(&mut world, 3);
        let target_player = spawn_playing_player(&mut world, 4);
        world.get_mut::<Viewers>(target_player).unwrap().0.extend([attacker, viewer]);
        let target_mob = world.spawn((ActorId { unique_id: 5, runtime_id: 5 }, Viewers([attacker].into_iter().collect()))).id();

        for target in [target_player, target_mob] {
            world.write_message(Attacked {
                attacker,
                target,
                outcome: AttackOutcome::Hit,
                magic_critical: true,
                dimension: DimensionId(0),
                position: Vec3::ZERO,
            });
        }
        world.run_system_once(send_attack_effects).unwrap();

        let magic = AnimatePacketAction::MagicCriticalHit as i8;
        assert_eq!(animations(&world, attacker), vec![(4, magic), (5, magic)]);
        assert_eq!(animations(&world, viewer), vec![(4, magic)]);
        assert_eq!(animations(&world, target_player), vec![(4, magic)]);
        assert!(animations(&world, outsider).is_empty());
    }
}
