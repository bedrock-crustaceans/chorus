use crate::actor::viewers::Viewers;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::player::PlayerFlags;
use crate::player::food::Eater;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Changed, Commands, Query};

pub fn track_joined_players(mut joins: MessageReader<PlayerConnectionMessage>, mut commands: Commands) {
    for message in joins.read() {
        let PlayerConnectionMessage::Joined { entity, .. } = message else { continue };
        commands.entity(*entity).insert(Viewers::default());
    }
}

pub fn sync_using_item(mut players: Query<(&Eater, &mut PlayerFlags), Changed<Eater>>) {
    for (eater, mut flags) in &mut players {
        let using = eater.0.is_some();
        if flags.using_item != using {
            flags.using_item = using;
        }
    }
}
