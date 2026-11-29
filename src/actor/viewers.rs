use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Local, Query, SystemSet, With, Without};
use std::collections::HashSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorSet {
    Load,
    Join,
    Simulate,
    Show,
    Notify,
    Move,
    Despawn,
    Remove,
}

#[derive(Component, Default, Debug)]
pub struct Viewers(pub HashSet<Entity>);

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NetworkOffset(pub f32);

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorSwingMessage {
    pub actor: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ActorBurningMessage {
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
    dimension: i32,
    center: (i32, i32),
    radius: i32,
    sees_hidden: bool,
}

pub fn update_viewers(
    mut actors: Query<(Entity, &Transform, &DimensionId, &ActorId, &mut Viewers), Without<Despawn>>,
    sessions: Query<&Session>,
    views: Query<(Entity, &ChunkView, &Gamemode)>,
    mut shown: MessageWriter<ActorShown>,
    mut hidden: MessageWriter<ActorHidden>,
    mut wanted: Local<Vec<Entity>>,
) {
    let watchers: Vec<Watcher> = views
        .iter()
        .filter(|(entity, ..)| sessions.get(*entity).is_ok_and(|session| session.get_state() == SessionState::Play))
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
                        && watcher.dimension == dimension.0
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
