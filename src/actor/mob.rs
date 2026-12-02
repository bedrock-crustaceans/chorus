use crate::actor::ai::{LOOK_AT_PLAYER, WANDER};
use crate::actor::hostile::{AttackDamage, BurnsInDaylight, CHASE_TARGET, Hostile, MELEE_ATTACK, NEAREST_PLAYER_TARGET, Target};
use crate::actor::item::MobDrop;
use crate::actor::kind::{ActorFlag, ActorKind, KindAttribute, SpawnContext};
use crate::actor::locomotion::KNOCKBACK_RESISTANCE_ATTRIBUTE;
use crate::actor::orb::ExperienceReward;
use crate::player::health::Health;
use bevy_ecs::prelude::{Commands, Component, Entity};

const MOB_GRAVITY: f32 = 0.08;
const MOB_DRAG: f32 = 0.98;
const PIG_HEALTH: f32 = 10.0;
const ZOMBIE_HEALTH: f32 = 20.0;
const ARMOR_STAND_HEALTH: f32 = 6.0;
const PIG_MOVEMENT: f32 = 0.25;
const ZOMBIE_MOVEMENT: f32 = 0.23;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Passive;

pub const ARMOR_STAND_IDENTIFIER: &str = "minecraft:armor_stand";
pub const PIG_IDENTIFIER: &str = "minecraft:pig";
pub const ZOMBIE_IDENTIFIER: &str = "minecraft:zombie";

fn spawn_armor_stand(commands: &mut Commands, context: SpawnContext) -> Entity {
    ARMOR_STAND.spawn_base(commands, &context).insert(Health::new(ARMOR_STAND_HEALTH)).id()
}

fn spawn_pig(commands: &mut Commands, context: SpawnContext) -> Entity {
    PIG.spawn_base(commands, &context)
        .insert((Health::new(PIG_HEALTH), ExperienceReward::new(1, 3), MobDrop::new("minecraft:porkchop", 1, 3), Passive))
        .id()
}

fn spawn_zombie(commands: &mut Commands, context: SpawnContext) -> Entity {
    ZOMBIE
        .spawn_base(commands, &context)
        .insert((
            Health::new(ZOMBIE_HEALTH),
            ExperienceReward::new(5, 5),
            MobDrop::new("minecraft:rotten_flesh", 0, 2),
            Target::default(),
            Hostile,
            BurnsInDaylight,
            AttackDamage { easy: 2.0, normal: 3.0, hard: 4.5 },
        ))
        .id()
}

pub const ARMOR_STAND: ActorKind = ActorKind::new(ARMOR_STAND_IDENTIFIER, 0.5, 1.975, spawn_armor_stand)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob()
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: "minecraft:health",
            min: 0.0,
            value: ARMOR_STAND_HEALTH,
            max: ARMOR_STAND_HEALTH,
        },
        KindAttribute {
            name: KNOCKBACK_RESISTANCE_ATTRIBUTE,
            min: 0.0,
            value: 1.0,
            max: 1.0,
        },
    ])
    .flags(&[ActorFlag::Gravity, ActorFlag::Collision]);

pub const PIG: ActorKind = ActorKind::new(PIG_IDENTIFIER, 0.9, 0.9, spawn_pig)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob()
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: "minecraft:health",
            min: 0.0,
            value: PIG_HEALTH,
            max: PIG_HEALTH,
        },
        KindAttribute {
            name: "minecraft:movement",
            min: 0.0,
            value: PIG_MOVEMENT,
            max: f32::MAX,
        },
    ])
    .goals(&[WANDER, LOOK_AT_PLAYER])
    .flags(&[ActorFlag::Gravity, ActorFlag::Collision, ActorFlag::Breathing, ActorFlag::Walking]);

pub const ZOMBIE: ActorKind = ActorKind::new(ZOMBIE_IDENTIFIER, 0.6, 1.9, spawn_zombie)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .mob()
    .blocks_building()
    .attributes(&[
        KindAttribute {
            name: "minecraft:health",
            min: 0.0,
            value: ZOMBIE_HEALTH,
            max: ZOMBIE_HEALTH,
        },
        KindAttribute {
            name: "minecraft:movement",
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
    use crate::actor::kind::ActorRegistry;
    use crate::actor::physics::Physics;
    use crate::actor::storage::{ActorIdentifier, save_all_actors};
    use crate::entity::components::actor_id::ActorId;
    use crate::entity::components::transform::Transform;
    use crate::level::Level;
    use crate::level::dimension_type::DimensionType;
    use crate::registry::block_registry::BlockRegistry;
    use crate::server::ServerState;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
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
            dimension: 0,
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
        world.insert_resource(ActorRegistry::vanilla());
        let level = Level::open(&directory, "test", 0, world.resource::<BlockRegistry>(), 1);
        let storage = level.storage().cloned().expect("storage opens");
        world.insert_resource(level);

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
            let loaded = (kind.load)(&mut world, nbt, 0).expect("actor loads");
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
}
