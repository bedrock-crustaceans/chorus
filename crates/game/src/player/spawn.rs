use crate::level::DimensionId;
use crate::level::player_data::StoredSpawn;
use crate::level::{DimensionAccess, Level};
use crate::registry::block_registry::BlockRegistry;
use crate::world::bed::bed_spawn_feet;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Component, Entity};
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
        Some(spawn) if dimensions.has_dimension(spawn.dimension) && dimensions.get_block(spawn.dimension, spawn.position.into(), 0).is_none() => RespawnTarget {
            dimension: spawn.dimension,
            feet: spawn.feet() + Vec3::Y,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::level::{DefaultLevel, Dimension, InLevel, Level, levels};
    use crate::worldgen::void::VoidGenerator;
    use bevy_ecs::prelude::World;

    #[test]
    fn a_bed_in_an_unloaded_chunk_is_kept_as_the_spawn() {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        let level = {
            let level = world.spawn(Level::in_memory("bed", 0)).id();
            world.insert_resource(DefaultLevel(level));
            level
        };
        world.spawn((
            Dimension::new(
                DimensionType::Overworld,
                VoidGenerator {
                    biome: 1,
                    air_id: 0,
                    min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                    sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
                },
            ),
            InLevel(level),
        ));
        let spawn = SpawnPoint {
            dimension: DimensionId(0),
            position: IVec3::new(5000, 64, 5000),
            forced: false,
        };
        let target = respawn_target(Some(&spawn), levels::default_level(&world), levels::dimension(&world, DimensionId(0)).unwrap(), &registry);
        assert!(!target.bed_missing);
        assert_eq!(target.feet, spawn.feet() + Vec3::Y);
    }
}
