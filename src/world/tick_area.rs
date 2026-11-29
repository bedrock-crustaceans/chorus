use crate::core::config::LevelConfig;
use crate::level::level::Level;
use crate::player::chunk_view::ChunkView;
use bevy_ecs::prelude::{Query, Res, ResMut};
use std::collections::{HashMap, HashSet};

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
