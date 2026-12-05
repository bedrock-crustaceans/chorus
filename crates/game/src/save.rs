use crate::level::Level;
use bevy_ecs::prelude::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    Background,
    Blocking,
}

pub fn save_world(world: &mut World, mode: SaveMode) -> Option<usize> {
    crate::actor::storage::save_all_actors(world);
    crate::player::persistence::save_players(world);
    let mut level = world.get_resource_mut::<Level>()?;
    match mode {
        SaveMode::Background if level.unsaved_count() == 0 => None,
        SaveMode::Background => Some(level.save()),
        SaveMode::Blocking => Some(level.save_blocking()),
    }
}
