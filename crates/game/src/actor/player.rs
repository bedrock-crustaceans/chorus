use crate::actor::viewers::Viewers;
use crate::network::handler::play::PlayerConnectionChanged;
use crate::player::PlayerFlags;
use crate::player::food::Eater;
use crate::player::item_use::using::ItemInUse;
use crate::player::potion::Drinker;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Changed, Commands, Or, Query};

pub fn track_joined_players(mut joins: MessageReader<PlayerConnectionChanged>, mut commands: Commands) {
    for message in joins.read() {
        let PlayerConnectionChanged::Joined { entity, .. } = message else { continue };
        commands.entity(*entity).insert(Viewers::default());
    }
}

pub fn sync_using_item(mut players: Query<(Option<&Eater>, Option<&Drinker>, Option<&ItemInUse>, &mut PlayerFlags), Or<(Changed<Eater>, Changed<Drinker>, Changed<ItemInUse>)>>) {
    for (eater, drinker, item_in_use, mut flags) in &mut players {
        let using = eater.is_some_and(|eater| eater.0.is_some()) || drinker.is_some_and(|drinker| drinker.0.is_some()) || item_in_use.is_some_and(|item| item.0.is_some());
        if flags.using_item != using {
            flags.using_item = using;
        }
    }
}
