//! Asks whether one actor may affect another, before anything passes through it or harms it.

use crate::actor::query::ActorView;
use crate::level::DimensionId;
use crate::math::Aabb;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Means {
    Projectile,
    Hook,
    Explosion,
    WindBurst,
    Firework,
    Potion,
    PotionCloud,
    Spin,
    Smash,
    Mob,
}

/// Asked every time something is about to reach an actor. Refused actors are treated as if they were not there.
#[derive(EntityEvent, Clone, Debug)]
pub struct TargetAttempt {
    #[event_target]
    pub entity: Entity,
    pub means: Means,
    /// What reaches the actor, such as the arrow.
    pub by: Option<Entity>,
    /// Who is behind it, such as the shooter.
    pub owner: Option<Entity>,
    cancelled: bool,
}

impl TargetAttempt {
    pub fn new(means: Means, entity: Entity, by: Option<Entity>, owner: Option<Entity>) -> Self {
        Self {
            entity,
            means,
            by,
            owner,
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

#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub by: Option<Entity>,
    pub owner: Option<Entity>,
    pub dimension: DimensionId,
    pub area: Aabb,
}

#[derive(Debug)]
pub struct Reaches {
    pub means: Means,
    pub players_only: bool,
    pub reaches: Vec<Reach>,
}

impl Reaches {
    pub fn new(means: Means, reaches: impl IntoIterator<Item = Reach>) -> Self {
        Self {
            means,
            players_only: false,
            reaches: reaches.into_iter().collect(),
        }
    }

    pub fn of_players(self) -> Self {
        Self { players_only: true, ..self }
    }
}

#[derive(Resource, Default, Debug)]
pub struct Refusals(HashMap<Means, HashSet<(Option<Entity>, Entity)>>);

#[derive(SystemParam)]
pub struct Targeting<'w> {
    refusals: Option<Res<'w, Refusals>>,
}

impl Targeting<'_> {
    pub fn allows(&self, means: Means, by: impl Into<Option<Entity>>, target: Entity) -> bool {
        let refused = self.refusals.as_ref().and_then(|refusals| refusals.0.get(&means));
        refused.is_none_or(|refused| !refused.contains(&(by.into(), target)))
    }

    pub fn refuses_any(&self, means: Means) -> bool {
        let refused = self.refusals.as_ref().and_then(|refusals| refusals.0.get(&means));
        refused.is_some_and(|refused| !refused.is_empty())
    }
}

/// Runs right before the system that acts on what is in reach.
pub fn ask_targets(In(Reaches { means, players_only, reaches }): In<Reaches>, world: &mut World, actors: &mut QueryState<(ActorView, &DimensionId)>) {
    let mut attempts = Vec::new();
    if !reaches.is_empty() {
        for (actor, dimension) in actors.iter(world).filter(|(actor, _)| !players_only || actor.is_player()) {
            let area = actor.aabb().unwrap_or_else(|| Aabb::new(actor.feet(), actor.feet()));
            let near = reaches
                .iter()
                .filter(|reach| reach.dimension == *dimension && reach.by != Some(actor.entity) && reach.area.intersects_inclusive(&area));
            attempts.extend(near.map(|reach| TargetAttempt::new(means, actor.entity, reach.by, reach.owner)));
        }
    }
    let mut refused = HashSet::new();
    for mut attempt in attempts {
        world.trigger_ref(&mut attempt);
        if attempt.cancelled {
            refused.insert((attempt.by, attempt.entity));
        }
    }
    world.get_resource_or_init::<Refusals>().0.insert(means, refused);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::physics::Physics;
    use crate::entity::components::transform::Transform;
    use bevy_ecs::system::RunSystemOnce;
    use glam::Vec3;

    #[test]
    fn only_who_is_in_reach_is_asked_and_answers_last_until_the_next_time() {
        let mut world = World::new();
        let body = |x: f32, dimension| (Transform::at(Vec3::new(x, 0.0, 0.0)), DimensionId(dimension), Physics::new(0.6, 1.8, 0.0, 0.0));
        let near = world.spawn(body(1.0, 0)).id();
        let far = world.spawn(body(50.0, 0)).id();
        let elsewhere = world.spawn(body(1.0, 1)).id();
        let by = world.spawn(body(0.0, 0)).id();
        world.add_observer(|mut attempt: On<TargetAttempt>| attempt.cancel());
        let ask = |world: &mut World, reaches: Vec<Reach>| {
            world.run_system_once_with(ask_targets, Reaches::new(Means::Projectile, reaches)).unwrap();
            world
                .run_system_once(move |targeting: Targeting| [near, far, elsewhere, by].map(|target| targeting.allows(Means::Projectile, by, target)))
                .unwrap()
        };
        let reach = Reach {
            by: Some(by),
            owner: None,
            dimension: DimensionId(0),
            area: Aabb::new(Vec3::splat(-2.0), Vec3::splat(2.0)),
        };
        assert_eq!(ask(&mut world, vec![reach]), [false, true, true, true]);
        assert_eq!(ask(&mut world, Vec::new()), [true; 4]);
    }
}
