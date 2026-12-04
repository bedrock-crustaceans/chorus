pub mod biome;
mod bit_array;
pub mod chunk;
pub mod chunk_state;
pub mod dimension_definition;
pub mod dimension_type;
pub mod generator;
pub mod heightmap;
pub mod level;
pub mod light;
pub mod palette;
pub mod player_data;
pub mod plugin;
pub mod section_store;
pub mod storage;
pub mod sub_chunk;
pub mod tick;
pub mod tick_probe;
pub mod tick_world;
pub mod world_state;

#[cfg(test)]
mod test_util;

pub use level::Level;
pub use plugin::LevelPlugin;
pub use world_state::WorldState;

use bevy_ecs::prelude::{Component, Message};
use glam::Vec3;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DimensionId(pub i32);

#[derive(Message, Clone)]
pub struct BlockUpdatedMessage {
    pub dimension_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub layer: usize,
    pub block_id: i32,
}

#[derive(Message, Clone)]
pub struct LevelEventMessage {
    pub dimension_id: i32,
    pub event_id: i32,
    pub position: Vec3,
    pub data: i32,
}

#[derive(Message, Clone)]
pub struct LevelSoundMessage {
    pub dimension_id: i32,
    pub name: &'static str,
    pub position: Vec3,
    pub data: i32,
}
