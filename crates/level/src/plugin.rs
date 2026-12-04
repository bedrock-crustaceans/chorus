use crate::{BlockUpdatedMessage, LevelEventMessage, LevelSoundMessage};
use bevy_app::{App, Plugin};

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BlockUpdatedMessage>().add_message::<LevelEventMessage>().add_message::<LevelSoundMessage>();
    }
}
