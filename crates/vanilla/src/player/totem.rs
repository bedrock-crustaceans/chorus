use crate::actor::net::send_to_viewers;
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::{Inventory, PlayerInventory};
use crate::item::item_registry::ItemRegistry;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelEventRequest};
use crate::network::session::Session;
use crate::player::effect::{ActiveEffect, EffectKind, Effects};
use crate::player::health::{DamageSource, Health, LethalHit};
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v975::enums::ActorEvent;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Query, Res};

const TOTEM: &str = "minecraft:totem_of_undying";
const HEALTH_LEFT: f32 = 1.0;
const TOTEM_SOUND_EVENT: i32 = 1052;
const EFFECTS: [(EffectKind, u8, i32); 3] = [(EffectKind::Regeneration, 1, 900), (EffectKind::Absorption, 1, 100), (EffectKind::FireResistance, 0, 800)];

type Holder = (
    &'static mut PlayerInventory,
    &'static mut Health,
    &'static mut Effects,
    &'static ActorId,
    &'static Transform,
    &'static DimensionId,
    Option<&'static Viewers>,
);

fn take_one(inventory: &mut Inventory, slot: usize, totem: i16) -> bool {
    let Some(stack) = inventory.get(slot).filter(|stack| !stack.is_empty() && stack.id == totem).cloned() else {
        return false;
    };
    let left = ItemStack { count: stack.count - 1, ..stack };
    inventory.set(slot, if left.is_empty() { ItemStack::air() } else { left });
    true
}

pub fn use_totem(mut hit: On<LethalHit>, items: Res<ItemRegistry>, mut holders: Query<Holder>, mut sessions: Query<&mut Session>, mut events: MessageWriter<LevelEventRequest>) {
    if hit.is_survived() || matches!(hit.source, DamageSource::Void | DamageSource::Kill) {
        return;
    }
    let Some(totem) = items.get(TOTEM) else { return };
    let Ok((mut inventory, mut health, mut effects, actor, transform, dimension, viewers)) = holders.get_mut(hit.entity) else {
        return;
    };
    let held = inventory.held_slot() as usize;
    if !take_one(inventory.offhand_mut(), 0, totem) && !take_one(inventory.main_mut(), held, totem) {
        return;
    }
    hit.survive();

    health.set_absorption(0.0);
    health.set_current(HEALTH_LEFT);
    effects.clear();
    for (kind, amplifier, ticks) in EFFECTS {
        effects.set(kind, ActiveEffect::new(amplifier, ticks));
    }

    let packet = BedrockProtocol::ActorEventPacket(
        bedrock::protocol::v975::packets::ActorEventPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            event_id: ActorEvent::TalismanActivate,
            data: 0,
            fire_at_position: None,
        }
        .into(),
    );
    if let Some(viewers) = viewers {
        send_to_viewers(viewers, &mut sessions, &packet);
    }
    if let Ok(mut session) = sessions.get_mut(hit.entity) {
        session.send(packet);
    }
    events.write(LevelEventRequest {
        dimension: *dimension,
        event_id: TOTEM_SOUND_EVENT,
        position: transform.position,
        data: 0,
    });
}

pub struct TotemPlugin;

impl Plugin for TotemPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(use_totem);
    }
}
