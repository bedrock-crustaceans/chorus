use crate::generators::{DimensionGenerators, SeedParser};
use crate::{BlockUpdated, LevelEventRequest, LevelSoundRequest};
use bevy_app::{App, Plugin};

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimensionGenerators>()
            .init_resource::<crate::levels::DimensionIndex>()
            .init_resource::<crate::levels::OpenStorages>()
            .init_resource::<SeedParser>()
            .add_message::<BlockUpdated>()
            .add_message::<LevelEventRequest>()
            .add_message::<LevelSoundRequest>();
    }
}
