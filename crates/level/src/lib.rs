pub mod biome;
mod bit_array;
pub mod block_entity;
pub mod block_tick;
pub mod chunk;
pub mod chunk_actors;
pub mod chunk_state;
pub mod dimension_definition;
pub mod dimension_type;
pub mod generator;
pub mod generators;
pub mod heightmap;
pub mod level;
pub mod levels;
pub mod light;
pub mod palette;
pub mod player_data;
pub mod plugin;
pub mod section_store;
pub mod shapes;
pub mod storage;
pub mod sub_chunk;
pub mod tick;
pub mod tick_world;
pub mod world_state;

#[cfg(test)]
mod test_util;

pub use chorus_core::DimensionId;
pub use generator::dimension::Dimension;
pub use level::Level;
pub use levels::{
    DefaultLevel, DimensionAccess, DimensionAccessMut, DimensionIndex, Dimensions, DimensionsMut, InLevel, LevelDimensions, LevelOf, LevelStates, LevelStatesMut, Levels, LevelsMut, OpenStorages,
};
pub use plugin::LevelPlugin;
pub use world_state::WorldState;

use atomicow::CowArc;
use bevy_ecs::prelude::Message;
use chorus_block::BlockId;
use chorus_core::math::BlockPos;
use dimension_type::DimensionType;
use glam::Vec3;

impl From<DimensionType> for DimensionId {
    fn from(dimension_type: DimensionType) -> Self {
        Self(dimension_type.id())
    }
}

#[derive(Message, Clone)]
pub struct BlockUpdated {
    pub dimension: DimensionId,
    pub pos: BlockPos,
    pub layer: usize,
    pub block: BlockId,
}

#[derive(Message, Clone)]
pub struct LevelEventRequest {
    pub dimension: DimensionId,
    pub event_id: i32,
    pub position: Vec3,
    pub data: i32,
}

#[derive(Message, Clone)]
pub struct LevelSoundRequest {
    pub dimension: DimensionId,
    pub name: CowArc<'static, str>,
    pub position: Vec3,
    pub data: i32,
    pub source: Option<SoundSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundSource {
    pub identifier: String,
    pub unique_id: i64,
}
