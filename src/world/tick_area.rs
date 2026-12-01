use crate::core::config::LevelConfig;
use crate::level::level::Level;
use crate::level::world_state::WorldState;
use crate::player::chunk_view::ChunkView;
use bevy_ecs::prelude::{Query, Res, ResMut, Resource};
use std::collections::{HashMap, HashSet};

#[derive(Resource, Default, Debug)]
pub struct SimulatedChunks {
    chunks: HashSet<(i32, (i32, i32))>,
    centres: Vec<(i32, (i32, i32))>,
    distance: i32,
}

impl SimulatedChunks {
    pub fn contains(&self, dimension: i32, chunk: (i32, i32)) -> bool {
        self.chunks.contains(&(dimension, chunk))
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

pub fn update_simulated_chunks(mut simulated: ResMut<SimulatedChunks>, config: Res<LevelConfig>, views: Query<&ChunkView>) {
    let distance = config.tick_distance.min(config.view_distance).max(0);
    let mut centres: Vec<(i32, (i32, i32))> = views.iter().filter_map(|view| Some((view.dimension, view.center?))).collect();
    centres.sort_unstable();
    if simulated.distance == distance && simulated.centres == centres {
        return;
    }
    simulated.chunks.clear();
    for &(dimension, (center_x, center_z)) in &centres {
        for dx in -distance..=distance {
            for dz in -distance..=distance {
                if dx * dx + dz * dz <= distance * distance {
                    simulated.chunks.insert((dimension, (center_x + dx, center_z + dz)));
                }
            }
        }
    }
    simulated.centres = centres;
    simulated.distance = distance;
}

pub fn apply_light_changes(mut level: ResMut<Level>, world_state: Res<WorldState>) {
    level.update_sky_darken(&world_state);
    level.apply_light_changes();
}

pub fn update_tick_areas(mut level: ResMut<Level>, config: Res<LevelConfig>, views: Query<&ChunkView>) {
    let mut centres: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
    for view in &views {
        if let Some(center) = view.center {
            centres.entry(view.dimension).or_default().push(center);
        }
    }
    level.set_tick_areas(&centres, config.tick_distance);
}

pub fn simulated_chunks(views: impl IntoIterator<Item = (i32, (i32, i32))>, distance: i32) -> Vec<(i32, (i32, i32))> {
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
