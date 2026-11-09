use crate::actor::kind::{ActorKind, KindAttribute, SpawnContext};
use crate::actor::orb::ExperienceReward;
use crate::player::health::Health;
use bedrock::protocol::v662::enums::ActorFlags;
use bevy_ecs::prelude::{Commands, Entity};

const MOB_GRAVITY: f32 = 0.08;
const MOB_DRAG: f32 = 0.98;
const PIG_HEALTH: f32 = 10.0;

pub const ARMOR_STAND_IDENTIFIER: &str = "minecraft:armor_stand";
pub const PIG_IDENTIFIER: &str = "minecraft:pig";

fn spawn_armor_stand(commands: &mut Commands, context: SpawnContext) -> Entity {
    ARMOR_STAND.spawn_base(commands, &context).id()
}

fn spawn_pig(commands: &mut Commands, context: SpawnContext) -> Entity {
    PIG.spawn_base(commands, &context).insert((Health::new(PIG_HEALTH), ExperienceReward::new(1, 3))).id()
}

pub const ARMOR_STAND: ActorKind = ActorKind::new(ARMOR_STAND_IDENTIFIER, 0.5, 1.975, spawn_armor_stand)
    .physics(MOB_GRAVITY, MOB_DRAG)
    .attributes(&[KindAttribute {
        name: "minecraft:health",
        min: 0.0,
        value: 6.0,
        max: 6.0,
    }])
    .flags(&[ActorFlags::HasGravity, ActorFlags::HasCollision]);

pub const PIG: ActorKind = ActorKind::new(PIG_IDENTIFIER, 0.9, 0.9, spawn_pig)
    .physics(MOB_GRAVITY, MOB_DRAG)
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
            value: 0.25,
            max: f32::MAX,
        },
    ])
    .flags(&[ActorFlags::HasGravity, ActorFlags::HasCollision, ActorFlags::Breathing, ActorFlags::CanWalk]);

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
