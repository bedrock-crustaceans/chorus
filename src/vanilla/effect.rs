use crate::entity::components::actor_id::ActorId;
use crate::movement::{MovementAttributes, MovementEffects};
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::effect::{ActiveEffect, EffectChange, EffectKind, Effects};
use crate::server::ServerState;
use crate::server_auth::movement::AuthoritativeMovement;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v898::packets::{MobEffectEvent, MobEffectPacket};
use bevy_ecs::prelude::{Query, Res};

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

fn movement_packet(actor: &ActorId, effects: &Effects, movement: Option<&AuthoritativeMovement>) -> BedrockProtocol {
    let (attributes, sprinting, mut movement_effects, soul_speed_boost) = movement.map_or((MovementAttributes::default(), false, MovementEffects::default(), None), |movement| {
        (movement.state.attributes, movement.state.sprinting, movement.state.effects, movement.state.soul_speed_boost)
    });
    effects.apply_to_movement(&mut movement_effects);
    super::movement::movement_attributes_packet(actor, &attributes, sprinting, &movement_effects, soul_speed_boost)
}

type Syncing = (&'static mut Effects, &'static ActorId, Option<&'static mut Session>, Option<&'static mut AuthoritativeMovement>);

pub fn sync_effects(state: Res<ServerState>, mut targets: Query<Syncing>) {
    for (mut effects, actor, session, mut movement) in &mut targets {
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
            if let Some(movement) = movement.as_mut() {
                movement.correction.note_external();
            }
        }
        if effects.take_movement_dirty() {
            session.send(movement_packet(actor, &effects, movement.as_deref()));
        }
    }
}
