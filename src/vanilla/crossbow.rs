use crate::actor::projectile::Launcher;
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::item::item_data::enchantment;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::crossbow::{ChargeFinishedMessage, Charger, Chargers, Multishot};
use crate::registry::item_registry::ItemRegistry;
use crate::vanilla::actor::send_to_viewers;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v975::enums::ActorEvent;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, Res, ResMut};

const CROSSBOW: &str = "minecraft:crossbow";
const ARROW: &str = "minecraft:arrow";
const FIREWORK_ROCKET: &str = "minecraft:firework_rocket";
const CHARGED_ITEM_KEY: &str = "chargedItem";
const POWER: f32 = 3.15;
const MULTISHOT_COUNT: u16 = 3;
const MULTISHOT_SPREAD_DEGREES: f32 = 10.0;
const FIRE_SOUND: &str = "crossbow.shoot";
const SINGLE_WEAR: i32 = 1;
const MULTISHOT_WEAR: i32 = 3;

pub fn register_chargers(items: Res<ItemRegistry>, mut chargers: ResMut<Chargers>) {
    let (Some(crossbow), Some(arrow)) = (items.get(CROSSBOW), items.get(ARROW)) else { return };
    let ammunition: Vec<i16> = [Some(arrow), items.get(FIREWORK_ROCKET)].into_iter().flatten().collect();
    chargers.0.insert(
        crossbow,
        Charger {
            charged_key: CHARGED_ITEM_KEY,
            ammunition,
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
                riptide: None,
            },
            multishot: Some(Multishot {
                enchantment: enchantment::MULTISHOT,
                count: MULTISHOT_COUNT,
                spread_degrees: MULTISHOT_SPREAD_DEGREES,
            }),
            fire_sound: FIRE_SOUND,
            single_wear: SINGLE_WEAR,
            multishot_wear: MULTISHOT_WEAR,
        },
    );
}

pub fn send_charge_finished(mut reader: MessageReader<ChargeFinishedMessage>, actors: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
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
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn the_vanilla_crossbow_charger_matches_the_decompiled_values() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.init_resource::<Chargers>();
        world.run_system_once(register_chargers).expect("chargers register");
        let crossbow = world.resource::<ItemRegistry>().get(CROSSBOW).unwrap();
        let charger = &world.resource::<Chargers>().0[&crossbow];
        assert_eq!(charger.charged_key, "chargedItem");
        assert_eq!(charger.launcher.power, 3.15);
        assert_eq!(charger.multishot.map(|multishot| (multishot.count, multishot.spread_degrees)), Some((3, 10.0)));
        assert_eq!((charger.single_wear, charger.multishot_wear), (1, 3));
        assert_eq!(charger.fire_sound, "crossbow.shoot");
        let rocket = world.resource::<ItemRegistry>().get(FIREWORK_ROCKET).unwrap();
        assert_eq!(charger.ammunition.len(), 2);
        assert!(charger.ammunition.contains(&rocket));
    }
}
