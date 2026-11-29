use crate::entity::components::actor_id::ActorId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::effect::{ActiveEffect, BASE_MOVEMENT_SPEED, EffectChange, EffectKind, Effects};
use crate::server::ServerState;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v729::packets::{AttributeData, UpdateAttributesPacket};
use bedrock::protocol::v898::packets::{MobEffectEvent, MobEffectPacket};
use bevy_ecs::prelude::{Query, Res};

const MOVEMENT_ATTRIBUTE: &str = "minecraft:movement";

fn effect_packet(actor: &ActorId, tick: i64, kind: EffectKind, change: EffectChange, effect: &ActiveEffect) -> BedrockProtocol {
    BedrockProtocol::MobEffectPacket(
        MobEffectPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            event_id: match change {
                EffectChange::Added => MobEffectEvent::Add,
                EffectChange::Updated => MobEffectEvent::Update,
                EffectChange::Removed => MobEffectEvent::Remove,
            },
            effect_id: i32::from(kind.id()),
            effect_amplifier: i32::from(effect.amplifier),
            show_particles: effect.show_particles,
            effect_duration_ticks: effect.remaining,
            tick: tick.max(0) as u64,
            ambient: effect.ambient,
        }
        .into(),
    )
}

fn movement_attribute_packet(actor: &ActorId, multiplier: f32) -> BedrockProtocol {
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![AttributeData {
                min_value: 0.0,
                max_value: f32::MAX,
                current_value: BASE_MOVEMENT_SPEED * multiplier,
                default_min: 0.0,
                default_max: f32::MAX,
                default_value: BASE_MOVEMENT_SPEED,
                attribute_name: MOVEMENT_ATTRIBUTE.to_string(),
                attribute_modifiers: vec![],
            }],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

type Syncing = (&'static mut Effects, &'static ActorId, Option<&'static mut Session>);

pub fn sync_effects(state: Res<ServerState>, mut targets: Query<Syncing>) {
    for (mut effects, actor, session) in &mut targets {
        if !effects.has_pending() {
            continue;
        }
        let Some(mut session) = session else {
            effects.take_changes();
            effects.take_movement_dirty();
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }

        for (kind, change) in effects.take_changes() {
            let packet = match (change, effects.get(kind)) {
                (EffectChange::Removed, _) => effect_packet(actor, state.tick(), kind, change, &ActiveEffect::new(0, 0)),
                (_, Some(effect)) => effect_packet(actor, state.tick(), kind, change, effect),
                (_, None) => continue,
            };
            session.send(packet);
        }
        if effects.take_movement_dirty() {
            session.send(movement_attribute_packet(actor, effects.movement_multiplier()));
        }
    }
}
