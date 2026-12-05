use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::server::ServerState;
use crate::world::chunks::DimensionSwitched;
use crate::world::chunks::net::ClientWorldState;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Local, Query, Res, With, Without};
use std::collections::HashSet;

#[derive(Component, Default, Debug)]
pub struct Viewers(pub HashSet<Entity>);

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NetworkOffset(pub f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Viewers,
    ViewersAndSelf,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorSwung {
    pub actor: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorBurningChanged {
    pub actor: Entity,
    pub burning: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorShown {
    pub actor: Entity,
    pub viewer: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorHidden {
    pub viewer: Entity,
    pub unique_id: i64,
}

#[derive(Message, Clone, Debug)]
pub struct ActorRemoved {
    pub unique_id: i64,
    pub viewers: Vec<Entity>,
}

#[derive(Component, Debug)]
pub struct Despawn;

struct Watcher {
    entity: Entity,
    dimension: DimensionId,
    center: (i32, i32),
    radius: i32,
    sees_hidden: bool,
}

pub fn forget_actors_after_dimension_switch(mut switched: MessageReader<DimensionSwitched>, mut actors: Query<&mut Viewers>) {
    for message in switched.read() {
        for mut viewers in &mut actors {
            if viewers.0.contains(&message.entity) {
                viewers.0.remove(&message.entity);
            }
        }
    }
}

pub fn update_viewers(
    mut actors: Query<(Entity, &Transform, &DimensionId, &ActorId, &mut Viewers), Without<Despawn>>,
    sessions: Query<&Session>,
    server: Res<ServerState>,
    loading: Query<&ClientWorldState>,
    views: Query<(Entity, &ChunkView, &Gamemode)>,
    mut shown: MessageWriter<ActorShown>,
    mut hidden: MessageWriter<ActorHidden>,
    mut wanted: Local<Vec<Entity>>,
) {
    let watchers: Vec<Watcher> = views
        .iter()
        .filter(|(entity, ..)| sessions.get(*entity).is_ok_and(|session| session.get_state() == SessionState::Play))
        .filter(|(entity, ..)| !loading.get(*entity).is_ok_and(|state| state.is_loading(server.tick())))
        .filter_map(|(entity, view, gamemode)| {
            Some(Watcher {
                entity,
                dimension: view.dimension,
                center: view.center?,
                radius: view.radius,
                sees_hidden: !gamemode.visible(),
            })
        })
        .collect();

    for (actor_entity, transform, dimension, actor, mut viewers) in &mut actors {
        let chunk = ((transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
        let visible = views.get(actor_entity).map_or(true, |(.., gamemode)| gamemode.visible());
        wanted.clear();
        wanted.extend(
            watchers
                .iter()
                .filter(|watcher| {
                    watcher.entity != actor_entity
                        && (visible || watcher.sees_hidden)
                        && watcher.dimension == *dimension
                        && (chunk.0 - watcher.center.0).pow(2) + (chunk.1 - watcher.center.1).pow(2) <= watcher.radius * watcher.radius
                })
                .map(|watcher| watcher.entity),
        );
        if wanted.len() == viewers.0.len() && wanted.iter().all(|entity| viewers.0.contains(entity)) {
            continue;
        }
        let left: Vec<Entity> = viewers.0.iter().copied().filter(|entity| !wanted.contains(entity)).collect();
        for left in left {
            viewers.0.remove(&left);
            hidden.write(ActorHidden {
                viewer: left,
                unique_id: actor.unique_id,
            });
        }
        for &viewer in wanted.iter() {
            if viewers.0.insert(viewer) {
                shown.write(ActorShown { actor: actor_entity, viewer });
            }
        }
    }
}

pub fn despawn_actors(despawning: Query<(Entity, &ActorId, Option<&Viewers>), With<Despawn>>, mut removed: MessageWriter<ActorRemoved>, mut commands: Commands) {
    for (entity, actor, viewers) in &despawning {
        if let Some(viewers) = viewers {
            removed.write(ActorRemoved {
                unique_id: actor.unique_id,
                viewers: viewers.0.iter().copied().collect(),
            });
        }
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn a_player_who_switches_dimension_sees_every_actor_again() {
        let mut app = App::new();
        app.add_message::<DimensionSwitched>();
        let player = app.world_mut().spawn_empty().id();
        let other = app.world_mut().spawn_empty().id();
        let actor = app.world_mut().spawn(Viewers(HashSet::from([player, other]))).id();
        app.world_mut().write_message(DimensionSwitched { entity: player, network_id: 0 });
        app.world_mut().run_system_once(forget_actors_after_dimension_switch).unwrap();
        assert_eq!(app.world().get::<Viewers>(actor).unwrap().0, HashSet::from([other]));
    }
}
