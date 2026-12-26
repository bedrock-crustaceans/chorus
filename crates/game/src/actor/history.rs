use crate::actor::physics::Physics;
use crate::entity::components::transform::Transform;
use crate::interaction::rewind::BoxHistory;
use crate::level::DimensionId;
use crate::math::Aabb;
use crate::player::interaction::target_bounds;
use crate::player::movement::AuthoritativeMovement;
use crate::server::ServerState;
use bevy_ecs::prelude::{Added, Changed, Component, Or, Query, Res};

/// The boxes an actor was shown with during the last ticks.
#[derive(Component, Clone, Debug, Default)]
pub struct BodyHistory {
    dimension: DimensionId,
    boxes: BoxHistory,
}

impl BodyHistory {
    pub fn record(&mut self, tick: i64, dimension: DimensionId, bounds: Aabb) {
        if self.dimension != dimension {
            self.boxes.clear();
            self.dimension = dimension;
        }
        self.boxes.record(tick, bounds);
    }

    pub fn at(&self, tick: i64, dimension: DimensionId) -> Option<Aabb> {
        (self.dimension == dimension).then(|| self.boxes.at(tick)).flatten()
    }

    pub fn clear(&mut self) {
        self.boxes.clear();
    }
}

type Body<'a> = (&'a Transform, &'a DimensionId, Option<&'a AuthoritativeMovement>, Option<&'a Physics>, &'a mut BodyHistory);
type BodyChanged = Or<(Changed<Transform>, Changed<DimensionId>, Changed<AuthoritativeMovement>, Changed<Physics>, Added<BodyHistory>)>;

pub fn record_bodies(state: Res<ServerState>, mut bodies: Query<Body, BodyChanged>) {
    for (transform, dimension, movement, physics, mut history) in &mut bodies {
        if let Some(bounds) = target_bounds(transform, movement, physics) {
            history.record(state.tick(), *dimension, bounds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_dimension_change_forgets_the_old_dimension() {
        let bounds = Aabb::from_feet(Vec3::ZERO, 0.3, 1.8);
        let mut history = BodyHistory::default();
        history.record(1, DimensionId(0), bounds);
        assert_eq!(history.at(1, DimensionId(1)), None);
        history.record(2, DimensionId(1), bounds);
        assert_eq!(history.at(1, DimensionId(1)), None);
        assert_eq!(history.at(2, DimensionId(1)), Some(bounds));
    }
}
