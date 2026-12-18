use crate::level::DimensionId;
use crate::level::generator::dimension::Dimension;
use crate::level::light::{sky_darken, time_of_day};
use crate::level::tick::TickRegion;
use crate::level::{DimensionsMut, LevelStates};
use crate::world::chunks::loader::{ChunkArea, ChunkLoader, ChunkLoaders, LoaderOf, Ticking};
use bevy_ecs::prelude::{Query, ResMut, Resource, With};
use std::collections::HashSet;

/// Recomputes the tick areas and the set of ticking chunks, in [`crate::schedule::BlockStage::Load`].
#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TickingChunkSystems;

#[derive(Resource, Default, Debug)]
pub struct TickingChunks {
    chunks: HashSet<(DimensionId, (i32, i32))>,
    held: Vec<(DimensionId, ChunkArea)>,
}

impl TickingChunks {
    pub fn contains(&self, dimension: DimensionId, chunk: (i32, i32)) -> bool {
        self.chunks.contains(&(dimension, chunk))
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

pub fn update_ticking_chunks(mut ticking: ResMut<TickingChunks>, loaders: Query<(&ChunkLoader, &LoaderOf), With<Ticking>>, dimensions: Query<&Dimension>) {
    let held: Vec<(DimensionId, ChunkArea)> = loaders.iter().filter_map(|(loader, of)| Some((dimensions.get(of.0).ok()?.id(), loader.0))).collect();
    if ticking.held == held {
        return;
    }
    ticking.chunks = held.iter().flat_map(|(dimension, area)| area.chunks().map(move |chunk| (*dimension, (chunk.x, chunk.y)))).collect();
    ticking.held = held;
}

pub fn apply_light_changes(mut level: DimensionsMut, states: LevelStates) {
    for dimension in level.iter_mut() {
        let state = states.state_or_default(dimension.id());
        let darken = if dimension.definition().day_night {
            sky_darken(time_of_day(state.time), state.weather.rain_level, state.weather.lightning_level)
        } else {
            0
        };
        dimension.set_sky_darken(darken);
        dimension.apply_light_changes();
    }
}

pub fn update_tick_areas(mut dimensions: Query<(&mut Dimension, Option<&ChunkLoaders>)>, loaders: Query<&ChunkLoader, With<Ticking>>) {
    for (mut dimension, members) in &mut dimensions {
        let regions: Vec<TickRegion> = members
            .map_or(&[][..], ChunkLoaders::entities)
            .iter()
            .filter_map(|member| loaders.get(*member).ok())
            .map(|loader| loader.0.tick_region())
            .collect();
        dimension.set_tick_area(&regions);
    }
}

pub fn ticking_chunks(views: impl IntoIterator<Item = (DimensionId, (i32, i32))>, distance: i32) -> Vec<(DimensionId, (i32, i32))> {
    let mut chunks = HashSet::new();
    for (dimension, (center_x, center_z)) in views {
        for dx in -distance..=distance {
            for dz in -distance..=distance {
                if dx * dx + dz * dz <= distance * distance {
                    chunks.insert((dimension, (center_x + dx, center_z + dz)));
                }
            }
        }
    }
    let mut chunks: Vec<_> = chunks.into_iter().collect();
    chunks.sort_unstable();
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::ticking::{Active, update_ticking};
    use crate::entity::components::actor_id::ActorId;
    use crate::entity::components::transform::Transform;
    use crate::level::chunk::Chunk;
    use crate::level::dimension_type::DimensionType;
    use crate::level::{InLevel, Level};
    use crate::worldgen::void::VoidGenerator;
    use bevy_ecs::prelude::{IntoScheduleConfigs, Schedule, World};
    use glam::IVec2;
    use glam::Vec3;
    use std::sync::Arc;

    #[test]
    fn a_ticking_loader_ticks_its_area_with_no_player_near() {
        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            VoidGenerator {
                biome: 1,
                air_id: 0,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let id = dimension.id();
        for x in 97..=103 {
            for z in -3..=3 {
                dimension.insert_chunk(x, z, Arc::new(Chunk::new(x, z, 0, 1, 0, 1)));
            }
        }
        let mut world = World::new();
        world.init_resource::<TickingChunks>();
        let level = world.spawn(Level::in_memory("ticking", 0)).id();
        let dimension = world.spawn((dimension, InLevel(level))).id();
        let loader = world.spawn((ChunkLoader(ChunkArea::around(IVec2::new(100, 0), 1)), LoaderOf(dimension), Ticking)).id();
        let inside = world.spawn((ActorId { unique_id: 0, runtime_id: 0 }, Transform::at(Vec3::new(101.0 * 16.0, 64.0, 8.0)), id)).id();
        let outside = world.spawn((ActorId { unique_id: 1, runtime_id: 1 }, Transform::at(Vec3::new(103.0 * 16.0, 64.0, 8.0)), id)).id();
        let mut schedule = Schedule::default();
        schedule.add_systems((update_tick_areas, update_ticking_chunks, update_ticking).chain());
        schedule.run(&mut world);

        let mut tickable = Vec::new();
        world.get::<Dimension>(dimension).unwrap().tickable_chunks(&mut tickable);
        tickable.sort_unstable();
        let area: Vec<(i32, i32)> = (99..=101).flat_map(|x| (-1..=1).map(move |z| (x, z))).collect();
        assert_eq!(tickable, area);
        assert!(world.entity(inside).contains::<Active>());
        assert!(!world.entity(outside).contains::<Active>());

        world.entity_mut(loader).remove::<Ticking>();
        schedule.run(&mut world);
        world.get::<Dimension>(dimension).unwrap().tickable_chunks(&mut tickable);
        assert!(tickable.is_empty());
        assert!(!world.entity(inside).contains::<Active>());
    }
}
