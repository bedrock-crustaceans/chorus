use crate::level::level::Level;
use crate::level::player_data::StoredSpawn;
use crate::registry::block_registry::BlockRegistry;
use crate::world::bed::bed_spawn_feet;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Component, Entity};
use glam::{IVec3, Vec3};

#[derive(Message, Clone, Copy, Debug)]
pub struct SpawnPointChangedMessage {
    pub entity: Entity,
    pub position: IVec3,
    pub dimension: i32,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnPoint {
    pub dimension: i32,
    pub position: IVec3,
    pub forced: bool,
}

impl SpawnPoint {
    pub fn feet(&self) -> Vec3 {
        self.position.as_vec3() + Vec3::new(0.5, 0.0, 0.5)
    }
}

impl From<StoredSpawn> for SpawnPoint {
    fn from(stored: StoredSpawn) -> Self {
        Self {
            dimension: stored.dimension,
            position: stored.position,
            forced: stored.forced,
        }
    }
}

impl From<SpawnPoint> for StoredSpawn {
    fn from(spawn: SpawnPoint) -> Self {
        Self {
            position: spawn.position,
            dimension: spawn.dimension,
            forced: spawn.forced,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespawnTarget {
    pub dimension: i32,
    pub feet: Vec3,
    pub bed_missing: bool,
}

pub fn respawn_target(spawn: Option<&SpawnPoint>, level: &Level, registry: &BlockRegistry) -> RespawnTarget {
    let world = |bed_missing| RespawnTarget {
        dimension: 0,
        feet: level.spawn.as_vec3() + Vec3::new(0.5, 0.0, 0.5),
        bed_missing,
    };
    match spawn {
        Some(spawn) if level.has_dimension(spawn.dimension) && spawn.forced => RespawnTarget {
            dimension: spawn.dimension,
            feet: spawn.feet(),
            bed_missing: false,
        },
        Some(spawn) if level.has_dimension(spawn.dimension) => match bed_spawn_feet(level, registry, spawn.dimension, spawn.position) {
            Some(feet) => RespawnTarget {
                dimension: spawn.dimension,
                feet,
                bed_missing: false,
            },
            None => world(true),
        },
        _ => world(false),
    }
}
