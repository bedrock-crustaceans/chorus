use crate::actor::firework::RocketDefinition;
use crate::actor::fishing::FishingHook;
use crate::actor::net::send_to_viewers;
use crate::actor::projectile::{Critical, Flaming, Launcher, Projectile, ProjectileDefinition, ProjectileTraits, Projectiles};
use crate::actor::retrieval::Retrievable;
use crate::actor::viewers::{ActorShown, Viewers};
use crate::actor::wetness::WetnessRules;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::ActorFlags;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Has, Query, RemovedComponents};
use serde::Deserialize;
use std::collections::HashMap;

type AddActorPacket = <BedrockProtocol as ProtoVersionPackets>::AddActorPacket;

const PROJECTILE_FILE: &str = include_str!("projectiles.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectileFile {
    definitions: HashMap<String, ProjectileDefinition>,
    traits: HashMap<String, ProjectileTraits>,
    launchers: HashMap<String, Launcher>,
    wetness: WetnessRules,
    rockets: HashMap<String, RocketDefinition>,
}

pub fn vanilla_projectiles() -> Projectiles {
    let file: ProjectileFile = serde_json::from_str(PROJECTILE_FILE).expect("projectiles.json is valid");
    Projectiles {
        definitions: file.definitions,
        launchers: file.launchers,
        traits: file.traits,
        motions: HashMap::new(),
        wetness: file.wetness,
        rockets: file.rockets,
    }
}

fn spawn_packet(projectile: &Projectile, actor: &ActorId, transform: &Transform, owner: Option<i64>, hook: Option<(&FishingHook, i64)>, flags: i64) -> BedrockProtocol {
    let (position, velocity, rotation) = (transform.position, transform.velocity, transform.rotation);
    let mut actor_data = Vec::new();
    if let Some(owner) = owner {
        actor_data.push(DataItem {
            data_item_id: ActorDataIDs::Owner,
            data_item_type: DataItemType::Int64(owner),
        });
    }
    if let Some((hook, target)) = hook {
        actor_data.extend(crate::actor::fishing::sync::hook_data(hook, target));
    }
    if flags != 0 {
        actor_data.push(DataItem {
            data_item_id: ActorDataIDs::Reserved0,
            data_item_type: DataItemType::Int64(flags),
        });
    }
    if projectile.item.meta != 0 {
        actor_data.push(DataItem {
            data_item_id: ActorDataIDs::AuxValueData,
            data_item_type: DataItemType::Short(projectile.item.meta as i16),
        });
    }
    BedrockProtocol::AddActorPacket(
        AddActorPacket {
            target_actor_id: ActorUniqueID(actor.unique_id),
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_type: projectile.identifier.clone(),
            position: (position.x, position.y, position.z),
            velocity: (velocity.x, velocity.y, velocity.z),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            y_body_rotation: rotation.y,
            attributes: Vec::new(),
            actor_data,
            synced_properties: PropertySyncData {
                int_entries_list: Vec::new(),
                float_entries_list: Vec::new(),
            },
            actor_links: Vec::new(),
            passenger_of_block_data: None,
        }
        .into(),
    )
}

fn projectile_flags(projectile: &Projectile, retrievable: Option<&Retrievable>, critical: bool, flaming: bool) -> i64 {
    let retrieval = retrievable.map_or(0, |retrievable| {
        let enchanted = projectile.item.data.as_ref().is_some_and(|data| !data.enchantments.is_empty());
        (i64::from(enchanted) << ActorFlags::Enchanted as i64) | (i64::from(retrievable.returning) << ActorFlags::ReturnTrident as i64)
    });
    retrieval | (i64::from(critical) << ActorFlags::Critical as i64) | (i64::from(flaming) << ActorFlags::OnFire as i64)
}

fn flags_packet(actor: &ActorId, flags: i64) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: vec![DataItem {
                data_item_id: ActorDataIDs::Reserved0,
                data_item_type: DataItemType::Int64(flags),
            }],
            synced_properties: PropertySyncData {
                int_entries_list: Vec::new(),
                float_entries_list: Vec::new(),
            },
            tick: 0,
        }
        .into(),
    )
}

type FlaggedProjectile = (&'static Projectile, Option<&'static Retrievable>, &'static ActorId, &'static Viewers, Has<Critical>, Has<Flaming>);

pub fn send_return_flags(mut projectiles: Query<(&Projectile, &mut Retrievable, &ActorId, &Viewers, Has<Critical>, Has<Flaming>)>, mut sessions: Query<&mut Session>) {
    for (projectile, mut retrievable, actor, viewers, critical, flaming) in &mut projectiles {
        if retrievable.returning == retrievable.announced_returning {
            continue;
        }
        retrievable.announced_returning = retrievable.returning;
        let packet = flags_packet(actor, projectile_flags(projectile, Some(&retrievable), critical, flaming));
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_extinguished(mut extinguished: RemovedComponents<Flaming>, projectiles: Query<FlaggedProjectile>, mut sessions: Query<&mut Session>) {
    for entity in extinguished.read() {
        let Ok((projectile, retrievable, actor, viewers, critical, flaming)) = projectiles.get(entity) else {
            continue;
        };
        let packet = flags_packet(actor, projectile_flags(projectile, retrievable, critical, flaming));
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_projectile_spawns(
    mut reader: MessageReader<ActorShown>,
    projectiles: Query<(&Projectile, &ActorId, &Transform, Option<&FishingHook>, Option<&Retrievable>, Has<Critical>, Has<Flaming>)>,
    owners: Query<&ActorId>,
    mut sessions: Query<&mut Session>,
) {
    for shown in reader.read() {
        let (Ok((projectile, actor, transform, hook, retrievable, critical, flaming)), Ok(mut session)) = (projectiles.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let owner = projectile.owner.and_then(|owner| owners.get(owner).ok()).map(|owner| owner.unique_id);
        let hooked = hook.map(|hook| (hook, hook.target.and_then(|target| owners.get(target).ok()).map_or(0, |target| target.unique_id)));
        session.send(spawn_packet(projectile, actor, transform, owner, hooked, projectile_flags(projectile, retrievable, critical, flaming)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::enchantment;
    use crate::item::item_stack::ItemStack;
    use crate::player::item_use::ItemUseKind;
    use glam::Vec3;

    #[test]
    fn the_glint_and_return_flags_are_bits_52_and_53_of_the_first_flag_word() {
        let mut projectile = Projectile {
            identifier: "minecraft:thrown_trident".into(),
            owner: None,
            item: ItemStack::default(),
            age: 0,
            stuck: None,
        };
        let mut retrievable = Retrievable::default();
        assert_eq!(projectile_flags(&projectile, Some(&retrievable), false, false), 0);
        projectile.item.edit_data(|data| data.enchant(enchantment::LOYALTY, 1));
        assert_eq!(projectile_flags(&projectile, Some(&retrievable), false, false), 1 << 52);
        retrievable.returning = true;
        assert_eq!(projectile_flags(&projectile, Some(&retrievable), false, false), (1 << 52) | (1 << 53));
        assert_eq!(projectile_flags(&projectile, None, false, false), 0);
    }

    #[test]
    fn a_flag_update_keeps_the_critical_bit_and_drops_fire_once_extinguished() {
        let projectile = Projectile {
            identifier: "minecraft:arrow".into(),
            owner: None,
            item: ItemStack::default(),
            age: 0,
            stuck: None,
        };
        let critical = 1 << ActorFlags::Critical as i64;
        let on_fire = 1 << ActorFlags::OnFire as i64;
        assert_eq!(projectile_flags(&projectile, None, true, true), critical | on_fire);
        assert_eq!(projectile_flags(&projectile, None, true, false), critical);
    }

    #[test]
    fn every_vanilla_launcher_fires_a_defined_projectile() {
        let projectiles = vanilla_projectiles();
        assert!(!projectiles.launchers.is_empty());
        for (item, launcher) in &projectiles.launchers {
            assert!(projectiles.definitions.contains_key(&launcher.projectile), "{item}");
        }
        assert!(projectiles.definitions.contains_key("minecraft:wind_charge_projectile"));
    }

    #[test]
    fn spawn_offsets_follow_the_launcher_class() {
        let projectiles = vanilla_projectiles();
        let eye = Vec3::new(1.0, 2.0, 3.0);
        assert_eq!(projectiles.launchers["minecraft:bow"].origin(eye), eye);
        assert_eq!(projectiles.launchers["minecraft:splash_potion"].origin(eye), eye);
        for thrown in ["minecraft:snowball", "minecraft:egg", "minecraft:ender_pearl", "minecraft:ice_ball"] {
            assert_eq!(projectiles.launchers[thrown].origin(eye), eye, "{thrown}");
            assert_eq!(projectiles.launchers[thrown].uncertainty, 0.0, "{thrown}");
        }
        assert_eq!(projectiles.traits["minecraft:arrow"].offset, Some([0.0, -0.1, 0.0]));
    }

    #[test]
    fn the_experience_bottle_is_lobbed_like_a_splash_potion_and_drops_three_to_ten_experience() {
        let projectiles = vanilla_projectiles();
        let launcher = &projectiles.launchers["minecraft:experience_bottle"];
        assert_eq!(launcher.projectile, "minecraft:xp_bottle");
        assert_eq!((launcher.power, launcher.pitch_offset), (0.5, -20.0));
        assert_eq!(launcher.speed(None), Some(0.5));
        let bottle = &projectiles.definitions["minecraft:xp_bottle"];
        assert_eq!((bottle.gravity, bottle.inertia, bottle.liquid_inertia), (0.05, 0.99, 0.6));
        assert!(bottle.damage.is_none());
        let experience = bottle.experience.as_ref().unwrap();
        assert_eq!((experience.roll(|_| 0), experience.roll(|bound| bound - 1)), (3, 10));
        assert_eq!(experience.event_data() as u32, 0xFF38_5DC6);
    }

    #[test]
    fn only_stuck_projectiles_despawn() {
        let projectiles = vanilla_projectiles();
        assert_eq!(projectiles.definitions["minecraft:arrow"].stick_ticks, Some(1200));
        assert!(projectiles.traits["minecraft:thrown_trident"].persists_for_player_owner);
        assert!(!projectiles.traits["minecraft:arrow"].persists_for_player_owner);
    }

    #[test]
    fn the_wind_burst_uses_the_wind_explosion_level_event() {
        let projectiles = vanilla_projectiles();
        let burst = projectiles.definitions["minecraft:wind_charge_projectile"].burst.as_ref().unwrap();
        assert_eq!(burst.level_event, Some(3614));
    }

    #[test]
    fn a_trident_needs_ten_held_ticks_then_flies_at_full_power_regardless_of_the_hold() {
        let projectiles = vanilla_projectiles();
        let trident = &projectiles.launchers["minecraft:trident"];
        assert!(trident.fires_on(ItemUseKind::Release) && !trident.fires_on(ItemUseKind::Start));
        assert_eq!(trident.speed(None), None);
        assert_eq!(trident.speed(Some(9)), None);
        assert_eq!(trident.speed(Some(10)), Some(4.0));
        assert_eq!(trident.speed(Some(200)), Some(4.0));
        assert_eq!((trident.durability, trident.melee_wear, trident.uncertainty), (1, 1, 1.0));
        assert_eq!(projectiles.launchers["minecraft:bow"].melee_wear, 0);
        assert_eq!(trident.release_sound.map(|sound| sound.0), Some("item.trident.throw"));
    }

    #[test]
    fn impaling_adds_two_and_a_half_per_level_only_against_wet_targets() {
        let projectiles = vanilla_projectiles();
        let damage = projectiles.definitions["minecraft:thrown_trident"].damage.as_ref().unwrap();
        let mut item = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        item.edit_data(|data| data.enchant(enchantment::IMPALING, 3));
        assert_eq!(damage.amount(Vec3::new(4.0, 0.0, 0.0), 0), 8.0);
        assert_eq!(damage.bonus(&item, true), 7.5);
        assert_eq!(damage.bonus(&item, false), 0.0);
    }

    #[test]
    fn the_trident_bounces_back_off_an_entity_and_returns_for_loyalty() {
        let projectiles = vanilla_projectiles();
        let definition = &projectiles.definitions["minecraft:thrown_trident"];
        assert_eq!(definition.bounce, Some([-0.01, -0.1, -0.01]));
        let retrieval = definition.retrieval.as_ref().unwrap();
        assert_eq!((retrieval.return_enchantment, retrieval.ground_ticks), (enchantment::LOYALTY, 5));
    }
}
