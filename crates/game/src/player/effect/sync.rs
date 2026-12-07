use crate::actor::net::send_to_viewers;
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::movement::{MovementAttributes, MovementEffects};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::SyncedVisibleEffects;
use crate::player::effect::{ActiveEffect, EffectChange, EffectKind, Effects};
use crate::player::movement::AuthoritativeMovement;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use crate::server::ServerState;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v898::packets::MobEffectEvent;
use bedrock::protocol::v898::packets::MobEffectPacket;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::prelude::{Entity, Query, Res};

type SetActorDataPacket = <BedrockProtocol as ProtoVersionPackets>::SetActorDataPacket;

const MAX_VISIBLE_EFFECTS: usize = 8;
const EFFECT_ID_BITS: u32 = 6;
const MAX_PACKED_EFFECT_ID: u8 = (1 << EFFECT_ID_BITS) - 1;

pub fn pack_visible_effects(effects: &Effects) -> i64 {
    effects
        .iter()
        .filter(|(kind, effect)| effect.show_particles && (1..=MAX_PACKED_EFFECT_ID).contains(&kind.id()))
        .take(MAX_VISIBLE_EFFECTS)
        .fold(0i64, |packed, (kind, effect)| (((packed << EFFECT_ID_BITS) | i64::from(kind.id())) << 1) | i64::from(effect.ambient))
}

pub fn visible_effects_item(packed: i64) -> DataItem<BedrockProtocol> {
    DataItem {
        data_item_id: ActorDataIDs::VisibleMobEffects,
        data_item_type: DataItemType::Int64(packed),
    }
}

pub fn broadcast_visible_effects(mut changed: Query<(Entity, &Effects, &ActorId, &Viewers, &mut SyncedVisibleEffects)>, mut sessions: Query<&mut Session>) {
    for (entity, effects, actor, viewers, mut synced) in &mut changed {
        let packed = pack_visible_effects(effects);
        if packed == synced.0 {
            continue;
        }
        synced.0 = packed;
        let packet = BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![visible_effects_item(packed)],
                synced_properties: PropertySyncData {
                    int_entries_list: Vec::new(),
                    float_entries_list: Vec::new(),
                },
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
        if let Ok(mut session) = sessions.get_mut(entity) {
            session.send(packet);
        }
    }
}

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
    crate::player::movement::net::movement_attributes_packet(actor, &attributes, sprinting, &movement_effects, soul_speed_boost)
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
            if kind.pauses_movement_corrections()
                && let Some(movement) = movement.as_mut()
            {
                movement.correction.note_external();
            }
        }
        if effects.take_movement_dirty() {
            session.send(movement_packet(actor, &effects, movement.as_deref()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_effects_pack_the_id_then_the_ambient_bit_per_effect() {
        let mut effects = Effects::default();
        assert_eq!(pack_visible_effects(&effects), 0);
        effects.apply(EffectKind::Speed, ActiveEffect::new(0, 100));
        assert_eq!(pack_visible_effects(&effects), 1 << 1);
        let mut ambient = ActiveEffect::new(0, 100);
        ambient.ambient = true;
        effects.apply(EffectKind::Slowness, ambient);
        assert_eq!(pack_visible_effects(&effects), ((((1 << 1) << 6) | 2) << 1) | 1);
    }

    #[test]
    fn hidden_particles_and_freezing_ids_are_packed_by_the_flag_and_id_width() {
        let mut effects = Effects::default();
        let mut hidden = ActiveEffect::new(0, 100);
        hidden.show_particles = false;
        effects.apply(EffectKind::Speed, hidden);
        assert_eq!(pack_visible_effects(&effects), 0);
        effects.apply(EffectKind::Freezing, ActiveEffect::new(0, 100));
        assert_eq!(pack_visible_effects(&effects), 38 << 1);
    }
}
