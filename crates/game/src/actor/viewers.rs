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
use bevy_ecs::prelude::{Commands, Component, Entity, EntityCommands, EntityEvent, EntityWorldMut, Has, In, Local, Query, Res, With, Without, World};
use bevy_ecs::query::QueryData;
use std::collections::HashSet;

#[derive(Component, Default, Debug)]
pub struct Viewers(pub HashSet<Entity>);

/// Asked before `viewer` is shown the actor, and again every tick for as long as that is refused.
#[derive(EntityEvent, Clone, Debug)]
pub struct ViewAttempt {
    #[event_target]
    pub entity: Entity,
    pub viewer: Entity,
    cancelled: bool,
}

impl ViewAttempt {
    pub fn new(actor: Entity, viewer: Entity) -> Self {
        Self {
            entity: actor,
            viewer,
            cancelled: false,
        }
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

pub trait ViewerCommandsExt {
    /// Removes the actor from the client of `viewer`. A `ViewAttempt` brings it back unless that is refused.
    fn hide_from(&mut self, viewer: Entity) -> &mut Self;
}

impl ViewerCommandsExt for EntityCommands<'_> {
    fn hide_from(&mut self, viewer: Entity) -> &mut Self {
        self.queue_silenced(move |mut actor: EntityWorldMut| {
            let unique_id = actor.get::<ActorId>().map(|actor| actor.unique_id);
            let seen = actor.get_mut::<Viewers>().is_some_and(|mut viewers| viewers.0.remove(&viewer));
            if let Some(unique_id) = unique_id.filter(|_| seen) {
                actor.world_scope(|world| world.write_message(ActorHidden { viewer, unique_id }));
            }
        })
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Hidden;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SeesHidden;

#[derive(QueryData)]
pub struct Presence {
    pub gamemode: Option<&'static Gamemode>,
    pub hidden: Has<Hidden>,
}

impl PresenceItem<'_, '_> {
    pub fn is_present(&self) -> bool {
        !self.hidden && self.gamemode.is_none_or(Gamemode::visible)
    }
}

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
    sees_concealed: bool,
}

pub fn forget_actors_after_dimension_switch(mut switched: MessageReader<DimensionSwitched>, mut actors: Query<(&ActorId, &mut Viewers)>, mut hidden: MessageWriter<ActorHidden>) {
    for message in switched.read() {
        for (actor, mut viewers) in &mut actors {
            if viewers.0.remove(&message.entity) {
                hidden.write(ActorHidden {
                    viewer: message.entity,
                    unique_id: actor.unique_id,
                });
            }
        }
    }
}

pub fn update_viewers(
    mut actors: Query<(Entity, &Transform, &DimensionId, &ActorId, &mut Viewers, Has<Hidden>), Without<Despawn>>,
    sessions: Query<&Session>,
    server: Res<ServerState>,
    loading: Query<&ClientWorldState>,
    views: Query<(Entity, &ChunkView, &Gamemode, Has<SeesHidden>)>,
    mut hidden: MessageWriter<ActorHidden>,
    mut wanted: Local<Vec<Entity>>,
) -> Vec<ViewAttempt> {
    let mut attempts = Vec::new();
    let watchers: Vec<Watcher> = views
        .iter()
        .filter(|(entity, ..)| sessions.get(*entity).is_ok_and(|session| session.get_state() == SessionState::Play))
        .filter(|(entity, ..)| !loading.get(*entity).is_ok_and(|state| state.is_loading(server.tick())))
        .filter_map(|(entity, view, gamemode, marked)| {
            Some(Watcher {
                entity,
                dimension: view.dimension,
                center: view.center?,
                radius: view.radius,
                sees_hidden: marked || !gamemode.visible(),
                sees_concealed: marked,
            })
        })
        .collect();

    for (actor_entity, transform, dimension, actor, mut viewers, concealed) in &mut actors {
        let chunk = ((transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
        let visible = views.get(actor_entity).map_or(true, |(_, _, gamemode, _)| gamemode.visible());
        wanted.clear();
        wanted.extend(
            watchers
                .iter()
                .filter(|watcher| {
                    watcher.entity != actor_entity
                        && (!concealed || watcher.sees_concealed)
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
        let new = wanted.iter().filter(|viewer| !viewers.0.contains(viewer));
        attempts.extend(new.map(|&viewer| ViewAttempt::new(actor_entity, viewer)));
    }
    attempts
}

pub fn admit_viewers(In(attempts): In<Vec<ViewAttempt>>, world: &mut World) {
    for mut attempt in attempts {
        world.trigger_ref(&mut attempt);
        let ViewAttempt { entity: actor, viewer, cancelled } = attempt;
        if !cancelled
            && let Some(mut viewers) = world.get_mut::<Viewers>(actor)
            && viewers.0.insert(viewer)
        {
            world.write_message(ActorShown { actor, viewer });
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
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::{IntoSystem, On, Resource};
    use bevy_ecs::system::RunSystemOnce;
    use glam::Vec3;

    #[test]
    fn hidden_actors_and_spectators_are_not_present() {
        let mut world = bevy_ecs::world::World::new();
        let cases = [
            (world.spawn_empty().id(), true),
            (world.spawn(Gamemode::Adventure).id(), true),
            (world.spawn(Gamemode::Spectator).id(), false),
            (world.spawn((Gamemode::Adventure, Hidden)).id(), false),
            (world.spawn(Hidden).id(), false),
        ];
        for (entity, present) in cases {
            let seen = world.run_system_once(move |actors: Query<Presence>| actors.get(entity).unwrap().is_present()).unwrap();
            assert_eq!(seen, present);
        }
    }

    #[test]
    fn a_player_who_switches_dimension_is_told_to_remove_every_actor_it_saw() {
        let mut app = App::new();
        app.add_message::<DimensionSwitched>().add_message::<ActorHidden>();
        let player = app.world_mut().spawn_empty().id();
        let other = app.world_mut().spawn_empty().id();
        let seen = app.world_mut().spawn((ActorId { unique_id: 7, runtime_id: 7 }, Viewers(HashSet::from([player, other])))).id();
        let unseen = app.world_mut().spawn((ActorId { unique_id: 8, runtime_id: 8 }, Viewers(HashSet::from([other])))).id();
        app.world_mut().write_message(DimensionSwitched {
            entity: player,
            world: DimensionId(0),
        });
        app.world_mut().run_system_once(forget_actors_after_dimension_switch).unwrap();
        assert_eq!(app.world().get::<Viewers>(seen).unwrap().0, HashSet::from([other]));
        assert_eq!(app.world().get::<Viewers>(unseen).unwrap().0, HashSet::from([other]));
        let hidden: Vec<(Entity, i64)> = app
            .world_mut()
            .resource_mut::<Messages<ActorHidden>>()
            .drain()
            .map(|hidden| (hidden.viewer, hidden.unique_id))
            .collect();
        assert_eq!(hidden, vec![(player, 7)]);
    }

    fn viewing_app() -> App {
        let mut app = App::new();
        app.insert_resource(ServerState::new())
            .add_message::<ActorShown>()
            .add_message::<ActorHidden>()
            .add_message::<crate::network::session::state::SessionStateChanged>();
        app
    }

    fn spawn_player(app: &mut App, unique_id: i64, gamemode: Gamemode) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            crate::network::transport::SessionId {
                transport: "test",
                key: std::sync::Arc::from(unique_id.to_string()),
                encryption: false,
            },
            crate::network::session::login::LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: bedrock::network::login::NetworkSettings::default(),
                encryption: false,
            },
            &crate::core::config::NetworkLimitsConfig::default(),
        );
        let entity = app
            .world_mut()
            .spawn((
                session,
                ActorId {
                    unique_id,
                    runtime_id: unique_id as u64,
                },
                Transform::at(Vec3::new(0.0, 64.0, 0.0)),
                DimensionId(0),
                ChunkView {
                    center: Some((0, 0)),
                    radius: 4,
                    ..ChunkView::default()
                },
                gamemode,
                Viewers::default(),
            ))
            .id();
        app.world_mut()
            .run_system_once(
                move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
                },
            )
            .unwrap();
        entity
    }

    fn update(app: &mut App) -> (Vec<(Entity, Entity)>, Vec<(Entity, i64)>) {
        app.world_mut().run_system_once(update_viewers.pipe(admit_viewers)).unwrap();
        let shown = app.world_mut().resource_mut::<Messages<ActorShown>>().drain().map(|shown| (shown.actor, shown.viewer)).collect();
        let hidden = app
            .world_mut()
            .resource_mut::<Messages<ActorHidden>>()
            .drain()
            .map(|hidden| (hidden.viewer, hidden.unique_id))
            .collect();
        (shown, hidden)
    }

    #[test]
    fn a_hidden_player_is_never_shown_but_still_sees_others() {
        let mut app = viewing_app();
        let hidden = spawn_player(&mut app, 1, Gamemode::Survival);
        app.world_mut().entity_mut(hidden).insert(Hidden);
        let watcher = spawn_player(&mut app, 2, Gamemode::Survival);
        let spectator = spawn_player(&mut app, 3, Gamemode::Spectator);
        let (shown, _) = update(&mut app);
        assert!(shown.iter().all(|(actor, _)| *actor != hidden));
        assert!(shown.contains(&(watcher, hidden)));
        assert!(app.world().get::<Viewers>(hidden).unwrap().0.is_empty());
        assert!(!app.world().get::<Viewers>(spectator).unwrap().0.contains(&hidden));
    }

    #[test]
    fn hiding_a_player_removes_it_from_every_viewer() {
        let mut app = viewing_app();
        let player = spawn_player(&mut app, 1, Gamemode::Survival);
        let watcher = spawn_player(&mut app, 2, Gamemode::Survival);
        update(&mut app);
        assert!(app.world().get::<Viewers>(player).unwrap().0.contains(&watcher));
        app.world_mut().entity_mut(player).insert(Hidden);
        let (shown, hidden) = update(&mut app);
        assert!(shown.is_empty());
        assert_eq!(hidden, vec![(watcher, 1)]);
        assert!(app.world().get::<Viewers>(player).unwrap().0.is_empty());
        assert_eq!(app.world().get::<Gamemode>(player), Some(&Gamemode::Survival));
    }

    #[test]
    fn revealing_a_player_spawns_it_again() {
        let mut app = viewing_app();
        let player = spawn_player(&mut app, 1, Gamemode::Survival);
        app.world_mut().entity_mut(player).insert(Hidden);
        let watcher = spawn_player(&mut app, 2, Gamemode::Survival);
        update(&mut app);
        app.world_mut().entity_mut(player).remove::<Hidden>();
        let (shown, hidden) = update(&mut app);
        assert_eq!(shown, vec![(player, watcher)]);
        assert!(hidden.is_empty());
    }

    #[test]
    fn a_viewer_marked_as_seeing_hidden_sees_hidden_players() {
        let mut app = viewing_app();
        let hidden = spawn_player(&mut app, 1, Gamemode::Adventure);
        app.world_mut().entity_mut(hidden).insert((Hidden, SeesHidden));
        let other_hidden = spawn_player(&mut app, 2, Gamemode::Adventure);
        app.world_mut().entity_mut(other_hidden).insert((Hidden, SeesHidden));
        let player = spawn_player(&mut app, 3, Gamemode::Adventure);
        let (shown, _) = update(&mut app);
        assert!(shown.contains(&(hidden, other_hidden)));
        assert!(shown.contains(&(other_hidden, hidden)));
        assert!(shown.contains(&(player, hidden)));
        assert!(!shown.contains(&(hidden, player)));
        assert!(!app.world().get::<Viewers>(hidden).unwrap().0.contains(&player));
    }

    #[test]
    fn a_refused_viewer_is_shown_the_actor_once_that_is_over() {
        #[derive(Resource)]
        struct Refused(Option<Entity>);

        let mut app = viewing_app();
        app.insert_resource(Refused(None));
        app.add_observer(|mut attempt: On<ViewAttempt>, refused: Res<Refused>| {
            if refused.0 == Some(attempt.viewer) {
                attempt.cancel();
            }
        });
        let player = spawn_player(&mut app, 1, Gamemode::Adventure);
        let refused = spawn_player(&mut app, 2, Gamemode::Adventure);
        let other = spawn_player(&mut app, 3, Gamemode::Adventure);
        update(&mut app);
        app.insert_resource(Refused(Some(refused)));
        app.world_mut().commands().entity(player).hide_from(refused).hide_from(refused);
        app.world_mut().flush();
        assert_eq!(update(&mut app), (vec![], vec![(refused, 1)]));
        assert_eq!(update(&mut app), (vec![], vec![]));
        assert_eq!(app.world().get::<Viewers>(player).unwrap().0, HashSet::from([other]));
        app.insert_resource(Refused(None));
        assert_eq!(update(&mut app), (vec![(player, refused)], vec![]));
    }
}
