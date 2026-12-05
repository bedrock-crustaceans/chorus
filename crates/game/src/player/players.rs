use crate::level::DimensionId;
use crate::player::Player;
use crate::player::identity::PlayerIdentity;
use bevy_ecs::prelude::{Entity, Query, With};
use bevy_ecs::system::SystemParam;

#[derive(SystemParam)]
pub struct OnlinePlayers<'w, 's> {
    players: Query<'w, 's, (Entity, &'static PlayerIdentity, &'static DimensionId), With<Player>>,
}

impl OnlinePlayers<'_, '_> {
    pub fn by_name(&self, name: &str) -> Option<Entity> {
        self.players.iter().find(|(_, identity, _)| identity.name().eq_ignore_ascii_case(name)).map(|(entity, ..)| entity)
    }

    pub fn by_xuid(&self, xuid: &str) -> Option<Entity> {
        self.players.iter().find(|(_, identity, _)| !xuid.is_empty() && identity.xuid() == xuid).map(|(entity, ..)| entity)
    }

    pub fn identity(&self, player: Entity) -> Option<&PlayerIdentity> {
        self.players.get(player).ok().map(|(_, identity, _)| identity)
    }

    pub fn name(&self, player: Entity) -> Option<&str> {
        self.identity(player).map(PlayerIdentity::name)
    }

    pub fn dimension(&self, player: Entity) -> Option<DimensionId> {
        self.players.get(player).ok().map(|(.., dimension)| *dimension)
    }

    pub fn contains(&self, player: Entity) -> bool {
        self.players.contains(player)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Entity, &PlayerIdentity)> + '_ {
        self.players.iter().map(|(entity, identity, _)| (entity, identity))
    }

    pub fn in_dimension(&self, dimension: DimensionId) -> impl Iterator<Item = Entity> + '_ {
        self.players.iter().filter(move |(.., current)| **current == dimension).map(|(entity, ..)| entity)
    }

    pub fn count(&self) -> usize {
        self.players.iter().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    #[test]
    fn players_are_found_by_name_xuid_and_dimension() {
        let mut world = World::new();
        let steve = world.spawn((Player, PlayerIdentity::new("Steve".into(), "1".into(), None), DimensionId(0))).id();
        let alex = world.spawn((Player, PlayerIdentity::new("Alex".into(), "2".into(), None), DimensionId(1))).id();
        world
            .run_system_once(move |players: OnlinePlayers| {
                assert_eq!(players.by_name("steve"), Some(steve));
                assert_eq!(players.by_xuid("2"), Some(alex));
                assert_eq!(players.in_dimension(DimensionId(1)).collect::<Vec<_>>(), vec![alex]);
                assert_eq!(players.count(), 2);
                assert_eq!(players.name(alex), Some("Alex"));
            })
            .unwrap();
    }
}
