use crate::level::DimensionId;
use crate::level::player_data::StoredSpawn;
use crate::level::{DimensionAccess, Level};
use crate::registry::block_registry::BlockRegistry;
use crate::world::bed::bed_spawn_feet;
use crate::world::chunks::loader::ChunkArea;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Component, Entity};
use glam::IVec2;
use glam::{IVec3, Vec3};

#[derive(Message, Clone, Copy, Debug)]
pub struct SpawnPointChanged {
    pub entity: Entity,
    pub position: IVec3,
    pub dimension: DimensionId,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnPoint {
    pub dimension: DimensionId,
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
            dimension: DimensionId(stored.dimension),
            position: stored.position,
            forced: stored.forced,
        }
    }
}

impl From<SpawnPoint> for StoredSpawn {
    fn from(spawn: SpawnPoint) -> Self {
        Self {
            position: spawn.position,
            dimension: spawn.dimension.0,
            forced: spawn.forced,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespawnTarget {
    pub dimension: DimensionId,
    pub feet: Vec3,
    pub bed_missing: bool,
}

pub fn bed_area(spawn: Option<&SpawnPoint>, dimensions: &dyn DimensionAccess) -> Option<(DimensionId, ChunkArea)> {
    let spawn = spawn.filter(|spawn| !spawn.forced && dimensions.has_dimension(spawn.dimension))?;
    Some((spawn.dimension, ChunkArea::around(IVec2::new(spawn.position.x >> 4, spawn.position.z >> 4), 1)))
}

pub fn bed_area_loaded(spawn: Option<&SpawnPoint>, dimensions: &dyn DimensionAccess) -> bool {
    bed_area(spawn, dimensions).is_none_or(|(id, area)| {
        dimensions
            .dimension(id)
            .is_some_and(|dimension| area.chunks().all(|chunk| dimension.get_chunk(chunk.x, chunk.y).is_some()))
    })
}

pub fn respawn_target(spawn: Option<&SpawnPoint>, level: &Level, dimensions: &dyn DimensionAccess, registry: &BlockRegistry) -> RespawnTarget {
    let world = |bed_missing| RespawnTarget {
        dimension: DimensionId(0),
        feet: level.spawn.as_vec3() + Vec3::new(0.5, 0.0, 0.5),
        bed_missing,
    };
    match spawn {
        Some(spawn) if dimensions.has_dimension(spawn.dimension) && spawn.forced => RespawnTarget {
            dimension: spawn.dimension,
            feet: spawn.feet(),
            bed_missing: false,
        },
        Some(spawn) if dimensions.has_dimension(spawn.dimension) => match bed_spawn_feet(dimensions, registry, spawn.dimension, spawn.position) {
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
