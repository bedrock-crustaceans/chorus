use crate::actor::ai::{LOOK_AT_PLAYER, WANDER};
use crate::actor::hostile::{AttackDamage, BurnsInDaylight, CHASE_TARGET, Hostile, MELEE_ATTACK, NEAREST_PLAYER_TARGET, Target};
use crate::actor::identifiers::decode_client_actors;
use crate::actor::item::{ITEM_KIND, MobDrop};
use crate::actor::kind::{ActorFlag, ActorKind, ActorRegistry, KindAttribute};
use crate::actor::mob::Passive;
use crate::actor::orb::{ExperienceReward, ORB_KIND};
use bevy_app::{App, Plugin};
use chorus_vanilla_data::ACTOR_IDENTIFIERS;

const MOB_GRAVITY: f32 = 0.08;
const MOB_DRAG: f32 = 0.98;
const PIG_HEALTH: f32 = 10.0;
const ZOMBIE_HEALTH: f32 = 20.0;
const ARMOR_STAND_HEALTH: f32 = 6.0;
const PIG_MOVEMENT: f32 = 0.25;
const ZOMBIE_MOVEMENT: f32 = 0.23;
const ARMOR_STAND_KNOCKBACK_RESISTANCE: f32 = 1.0;

pub const ARMOR_STAND_IDENTIFIER: &str = "minecraft:armor_stand";
pub const PIG_IDENTIFIER: &str = "minecraft:pig";
pub const ZOMBIE_IDENTIFIER: &str = "minecraft:zombie";

pub const HEALTH_ATTRIBUTE: &str = "minecraft:health";
pub const MOVEMENT_ATTRIBUTE: &str = "minecraft:movement";
pub const KNOCKBACK_RESISTANCE_ATTRIBUTE: &str = "minecraft:knockback_resistance";

const PORKCHOP: &str = "minecraft:porkchop";
const ROTTEN_FLESH: &str = "minecraft:rotten_flesh";

pub struct VanillaActorsPlugin;

impl Plugin for VanillaActorsPlugin {
    fn build(&self, app: &mut App) {
        let mut kinds = app.world_mut().get_resource_or_init::<ActorRegistry>();
        kinds.register_all_clients(decode_client_actors(ACTOR_IDENTIFIERS));
        kinds.register_all(MOBS);
    }
}

const MOBS: [ActorKind; 3] = [ARMOR_STAND, PIG, ZOMBIE];

pub fn vanilla_actors() -> ActorRegistry {
    let mut kinds = ActorRegistry::default();
    kinds.register_all_clients(decode_client_actors(ACTOR_IDENTIFIERS));
    kinds.register(ITEM_KIND);
    kinds.register_all(MOBS);
    kinds.register(ORB_KIND);
    kinds
}

pub const ARMOR_STAND: ActorKind = ActorKind::new(ARMOR_STAND_IDENTIFIER, 0.5, 1.975)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob(0.0, ARMOR_STAND_KNOCKBACK_RESISTANCE)
    .health(ARMOR_STAND_HEALTH)
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: HEALTH_ATTRIBUTE,
            min: 0.0,
            value: ARMOR_STAND_HEALTH,
            max: ARMOR_STAND_HEALTH,
        },
        KindAttribute {
            name: KNOCKBACK_RESISTANCE_ATTRIBUTE,
            min: 0.0,
            value: ARMOR_STAND_KNOCKBACK_RESISTANCE,
            max: ARMOR_STAND_KNOCKBACK_RESISTANCE,
        },
    ])
    .flags(&[ActorFlag::Gravity, ActorFlag::Collision]);

pub const PIG: ActorKind = ActorKind::new(PIG_IDENTIFIER, 0.9, 0.9)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob(PIG_MOVEMENT, 0.0)
    .health(PIG_HEALTH)
    .components(&[&ExperienceReward::new(1, 3), &MobDrop::new(PORKCHOP, 1, 3), &Passive])
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: HEALTH_ATTRIBUTE,
            min: 0.0,
            value: PIG_HEALTH,
            max: PIG_HEALTH,
        },
        KindAttribute {
            name: MOVEMENT_ATTRIBUTE,
            min: 0.0,
            value: PIG_MOVEMENT,
            max: f32::MAX,
        },
    ])
    .goals(&[WANDER, LOOK_AT_PLAYER])
    .flags(&[ActorFlag::Gravity, ActorFlag::Collision, ActorFlag::Breathing, ActorFlag::Walking]);

pub const ZOMBIE: ActorKind = ActorKind::new(ZOMBIE_IDENTIFIER, 0.6, 1.9)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob(ZOMBIE_MOVEMENT, 0.0)
    .health(ZOMBIE_HEALTH)
    .components(&[
        &ExperienceReward::new(5, 5),
        &MobDrop::new(ROTTEN_FLESH, 0, 2),
        &Target(None),
        &Hostile,
        &BurnsInDaylight,
        &AttackDamage { easy: 2.0, normal: 3.0, hard: 4.5 },
    ])
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: HEALTH_ATTRIBUTE,
            min: 0.0,
            value: ZOMBIE_HEALTH,
            max: ZOMBIE_HEALTH,
        },
        KindAttribute {
            name: MOVEMENT_ATTRIBUTE,
            min: 0.0,
            value: ZOMBIE_MOVEMENT,
            max: f32::MAX,
        },
    ])
    .goals(&[MELEE_ATTACK, CHASE_TARGET, NEAREST_PLAYER_TARGET, WANDER, LOOK_AT_PLAYER])
    .flags(&[ActorFlag::Gravity, ActorFlag::Collision, ActorFlag::Breathing, ActorFlag::Walking]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::identifiers::{ClientActor, FIRST_CLIENT_ACTOR_ID, client_actor_entries};
    use crate::actor::item::MobDrop;
    use crate::actor::kind::ActorRegistry;
    use crate::actor::kind::{ActorKind, SpawnContext};
    use crate::actor::mob::Passive;
    use crate::actor::orb::ExperienceReward;
    use crate::actor::physics::Physics;
    use crate::actor::storage::{ActorIdentifier, save_all_actors};
    use crate::entity::components::actor_id::ActorId;
    use crate::entity::components::transform::Transform;
    use crate::level::dimension_type::DimensionType;
    use crate::level::{DefaultLevel, Level};
    use crate::player::health::Health;
    use crate::registry::block_registry::BlockRegistry;
    use crate::server::ServerState;
    use bevy_ecs::prelude::Entity;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_vanilla_data::VanillaBlocks;
    use glam::{Vec2, Vec3};

    fn spawn(world: &mut World, kind: &ActorKind, unique_id: i64, position: Vec3, rotation: Vec2, velocity: Vec3) -> Entity {
        let context = SpawnContext {
            actor: ActorId {
                unique_id,
                runtime_id: unique_id as u64,
            },
            position,
            rotation,
            velocity,
            dimension: crate::level::DimensionId(0),
        };
        kind.spawn_in_world(world, context)
    }

    #[test]
    fn mobs_spawn_with_rewards_drops_and_health() {
        let mut world = World::new();
        world.insert_resource(ServerState::new());
        let zombie = spawn(&mut world, &ZOMBIE, 1, Vec3::ZERO, Vec2::ZERO, Vec3::ZERO);
        let zombie = world.entity(zombie);
        assert_eq!((zombie.get::<ExperienceReward>().map(|reward| (reward.min, reward.max))), Some((5, 5)));
        assert!(zombie.get::<MobDrop>().is_some());
        let pig = spawn(&mut world, &PIG, 2, Vec3::ZERO, Vec2::ZERO, Vec3::ZERO);
        assert!(world.entity(pig).get::<Passive>().is_some() && world.entity(pig).get::<MobDrop>().is_some());
        let stand = spawn(&mut world, &ARMOR_STAND, 3, Vec3::ZERO, Vec2::ZERO, Vec3::ZERO);
        assert!(world.entity(stand).get::<Health>().is_some());
    }

    #[test]
    fn mobs_round_trip_through_storage() {
        let directory = std::env::temp_dir().join(format!("chorus_mob_storage_{}", std::process::id()));
        let mut world = World::new();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(ServerState::new());
        world.insert_resource(vanilla_actors());
        let (level, _) = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let storage = level.storage().cloned().expect("storage opens");
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));

        let pig_position = Vec3::new(20.5, 64.0, -3.25);
        let stand_position = Vec3::new(21.5, 64.0, -4.5);
        let pig = spawn(&mut world, &PIG, 101, pig_position, Vec2::new(10.0, 90.0), Vec3::new(0.0, 0.1, 0.25));
        let stand = spawn(&mut world, &ARMOR_STAND, 102, stand_position, Vec2::new(0.0, 45.0), Vec3::ZERO);
        world.get_mut::<Health>(pig).unwrap().set_current(4.0);

        save_all_actors(&mut world);
        world.despawn(pig);
        world.despawn(stand);
        let saved = storage.load_entities(DimensionType::Overworld, 1, -1).unwrap();
        assert_eq!(saved.len(), 2);

        for nbt in &saved {
            let nbtx::Value::Compound(tag) = nbt else { panic!("compound") };
            let Some(nbtx::Value::String(identifier)) = tag.get("identifier".as_bytes()) else {
                panic!("identifier")
            };
            let kind = *world.resource::<ActorRegistry>().get(&identifier.to_string()).expect("kind registered");
            let loaded = (kind.load)(&mut world, nbt, crate::level::DimensionId(0)).expect("actor loads");
            let loaded = world.entity(loaded);
            let (actor, transform) = (loaded.get::<ActorId>().unwrap(), loaded.get::<Transform>().unwrap());
            assert_eq!(loaded.get::<ActorIdentifier>().unwrap().0, kind.identifier);
            assert!(loaded.get::<Physics>().is_some());
            match kind.identifier {
                PIG_IDENTIFIER => {
                    assert_eq!(actor.unique_id, 101);
                    assert!((transform.position - pig_position).length() < 1e-5);
                    assert_eq!(transform.rotation, Vec2::new(10.0, 90.0));
                    assert!((transform.velocity - Vec3::new(0.0, 0.1, 0.25)).length() < 1e-5);
                    assert_eq!(loaded.get::<Health>().map(Health::current), Some(4.0));
                }
                ARMOR_STAND_IDENTIFIER => {
                    assert_eq!(actor.unique_id, 102);
                    assert!((transform.position - stand_position).length() < 1e-5);
                    assert_eq!(transform.rotation, Vec2::new(0.0, 45.0));
                }
                other => panic!("unexpected kind {other}"),
            }
        }

        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn vanilla_kinds_resolve_with_and_without_the_namespace() {
        let kinds = vanilla_actors();
        assert_eq!(kinds.resolve("pig").map(|kind| kind.identifier), Some("minecraft:pig"));
        assert_eq!(kinds.resolve("Minecraft:Armor_Stand").map(|kind| kind.identifier), Some("minecraft:armor_stand"));
        assert!(kinds.resolve("nothing").is_none());
    }

    #[test]
    fn summonable_names_skip_hidden_kinds_and_list_both_spellings() {
        let kinds = vanilla_actors();
        let names = kinds.summonable_names();
        assert!(names.contains(&"pig".to_owned()) && names.contains(&"minecraft:pig".to_owned()));
        assert!(!names.iter().any(|name| name.contains("item")));
    }

    #[test]
    fn the_identifier_list_holds_every_vanilla_identifier_once_with_its_data() {
        let data = decode_client_actors(ACTOR_IDENTIFIERS);
        let kinds = vanilla_actors();
        assert_eq!(kinds.clients().count(), data.len());
        for actor in &data {
            assert_eq!(kinds.client(&actor.identifier), Some(actor));
        }
        let entries = client_actor_entries(kinds.clients());
        for (actor, entry) in data.iter().zip(&entries) {
            assert_eq!(entry.get(b"id".as_slice()), Some(&nbtx::Value::String(actor.identifier.as_str().into())));
            assert_eq!(entry.get(b"rid".as_slice()), actor.numeric_id.map(nbtx::Value::Int).as_ref());
            assert_eq!(entry.get(b"hasspawnegg".as_slice()), Some(&nbtx::Value::Byte(i8::from(actor.spawn_egg))));
            assert_eq!(entry.get(b"summonable".as_slice()), Some(&nbtx::Value::Byte(i8::from(actor.summonable))));
        }
        for kind in [PIG, ZOMBIE, ARMOR_STAND, ITEM_KIND, ORB_KIND] {
            assert_eq!(kinds.clients().filter(|actor| actor.identifier == kind.identifier).count(), 1);
            assert!(kinds.client(kind.identifier).is_some_and(|actor| actor.numeric_id.is_some()));
            assert!(kinds.get(kind.identifier).is_some());
        }
    }

    #[test]
    fn a_custom_actor_is_appended_after_the_vanilla_identifiers() {
        let mut kinds = vanilla_actors();
        let vanilla = kinds.len();
        kinds.register_client(ClientActor::new("game:guide").runtime_identifier(PIG_IDENTIFIER).spawn_egg(true));
        kinds.register(ActorKind::new("game:balloon", 1.0, 1.0));
        let entries = client_actor_entries(kinds.clients());
        assert_eq!(entries.len(), vanilla + 2);
        assert_eq!(entries[vanilla].get(b"id".as_slice()), Some(&nbtx::Value::String("game:guide".into())));
        assert_eq!(entries[vanilla].get(b"rid".as_slice()), Some(&nbtx::Value::Int(FIRST_CLIENT_ACTOR_ID)));
        assert_eq!(entries[vanilla + 1].get(b"rid".as_slice()), Some(&nbtx::Value::Int(FIRST_CLIENT_ACTOR_ID + 1)));
        assert!(kinds.get("game:guide").is_none() && kinds.get("game:balloon").is_some());
        assert_eq!(
            kinds.client(PIG_IDENTIFIER),
            decode_client_actors(ACTOR_IDENTIFIERS).iter().find(|actor| actor.identifier == PIG_IDENTIFIER)
        );
    }
}
