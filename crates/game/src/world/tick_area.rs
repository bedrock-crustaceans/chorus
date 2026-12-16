use crate::core::config::LevelConfig;
use crate::level::DimensionId;
use crate::level::light::{sky_darken, time_of_day};
use crate::level::{DimensionsMut, LevelStates};
use crate::player::chunk_view::ChunkView;
use bevy_ecs::prelude::{Query, Res, ResMut, Resource};
use std::collections::{HashMap, HashSet};

/// Recomputes the tick areas and the set of ticking chunks, in [`crate::schedule::BlockStage::Load`].
#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TickingChunkSystems;

#[derive(Resource, Default, Debug)]
pub struct TickingChunks {
    chunks: HashSet<(DimensionId, (i32, i32))>,
    centres: Vec<(DimensionId, (i32, i32))>,
    distance: i32,
}

impl TickingChunks {
    pub fn contains(&self, dimension: DimensionId, chunk: (i32, i32)) -> bool {
        self.chunks.contains(&(dimension, chunk))
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

pub fn update_ticking_chunks(mut ticking: ResMut<TickingChunks>, config: Res<LevelConfig>, views: Query<&ChunkView>) {
    let distance = config.tick_distance;
    let mut centres: Vec<(DimensionId, (i32, i32))> = views.iter().filter_map(|view| Some((view.dimension, view.center?))).collect();
    centres.sort_unstable();
    if ticking.distance == distance && ticking.centres == centres {
        return;
    }
    ticking.chunks = ticking_chunks(centres.iter().copied(), distance).into_iter().collect();
    ticking.centres = centres;
    ticking.distance = distance;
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

pub fn update_tick_areas(mut level: DimensionsMut, config: Res<LevelConfig>, views: Query<&ChunkView>) {
    let mut centres: HashMap<DimensionId, Vec<(i32, i32)>> = HashMap::new();
    for view in &views {
        if let Some(center) = view.center {
            centres.entry(view.dimension).or_default().push(center);
        }
    }
    for dimension in level.iter_mut() {
        dimension.set_tick_area(centres.get(&dimension.id()).map_or(&[], Vec::as_slice), config.tick_distance);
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
