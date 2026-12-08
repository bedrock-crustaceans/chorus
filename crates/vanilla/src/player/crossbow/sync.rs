use crate::actor::net::send_to_viewers;
use crate::actor::projectile::Launcher;
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::item::item_data::enchantment;
use crate::network::session::Session;
use crate::player::crossbow::{ChargeFinished, CrossbowRules, Multishot};
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v975::enums::ActorEvent;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;

const ARROW: &str = "minecraft:arrow";
const FIREWORK_ROCKET: &str = "minecraft:firework_rocket";
const CHARGED_ITEM_KEY: &str = "chargedItem";
const POWER: f32 = 3.15;
const MULTISHOT_COUNT: u16 = 3;
const MULTISHOT_SPREAD_DEGREES: f32 = 10.0;
const FIRE_SOUND: &str = "crossbow.shoot";
const SINGLE_WEAR: i32 = 1;
const MULTISHOT_WEAR: i32 = 3;

pub fn vanilla_crossbow_rules() -> CrossbowRules {
    CrossbowRules {
        charged_key: CHARGED_ITEM_KEY,
        ammunition: vec![ARROW, FIREWORK_ROCKET],
        launcher: Launcher {
            projectile: ARROW.to_owned(),
            power: POWER,
            draw: None,
            ammunition: None,
            cooldown: 0,
            cooldown_category: None,
            pitch_offset: 0.0,
            spawn_offset: [0.0; 3],
            uncertainty: 1.0,
            toggle: None,
            durability: 0,
            melee_wear: 0,
            release_sound: None,
            release_sound_from_projectile: false,
            riptide: None,
            enchantments: None,
        },
        multishot: Some(Multishot {
            enchantment: enchantment::MULTISHOT,
            count: MULTISHOT_COUNT,
            spread_degrees: MULTISHOT_SPREAD_DEGREES,
        }),
        fire_sound: FIRE_SOUND,
        single_wear: SINGLE_WEAR,
        multishot_wear: MULTISHOT_WEAR,
    }
}

pub fn send_charge_finished(mut reader: MessageReader<ChargeFinished>, actors: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for finished in reader.read() {
        let Ok((actor, viewers)) = actors.get(finished.entity) else { continue };
        let packet = BedrockProtocol::ActorEventPacket(
            bedrock::protocol::v975::packets::ActorEventPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                event_id: ActorEvent::FinishedChargingItem,
                data: 0,
                fire_at_position: None,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
        if let Ok(mut session) = sessions.get_mut(finished.entity) {
            session.send(packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vanilla_crossbow_rules_match_the_vanilla_values() {
        let rules = vanilla_crossbow_rules();
        assert_eq!(rules.charged_key, "chargedItem");
        assert_eq!(rules.launcher.power, 3.15);
        assert_eq!(rules.multishot.map(|multishot| (multishot.count, multishot.spread_degrees)), Some((3, 10.0)));
        assert_eq!((rules.single_wear, rules.multishot_wear), (1, 3));
        assert_eq!(rules.fire_sound, "crossbow.shoot");
        assert_eq!(rules.ammunition, vec![ARROW, FIREWORK_ROCKET]);
    }
}
