use crate::level::DimensionId;
use bevy_ecs::prelude::Component;
use glam::IVec3;
use std::collections::{HashSet, VecDeque};

const LOAD_MARGIN: i32 = 1;
const RADIUS_COOLDOWN_TICKS: i64 = 100;

#[derive(Component, Default)]
pub struct ChunkView {
    pub(crate) dimension: DimensionId,
    pub(crate) switches: u32,
    pub radius: i32,
    pub center: Option<(i32, i32)>,
    pub pending: VecDeque<(i32, i32)>,
    pub sent: HashSet<(i32, i32)>,
    pub(crate) requested_radius: Option<i32>,
    pub(crate) radius_locked_until: i64,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewLoader;

impl ChunkView {
    pub fn dimension(&self) -> DimensionId {
        self.dimension
    }

    pub fn load_radius(&self) -> i32 {
        self.radius + LOAD_MARGIN
    }

    pub fn set_radius(&mut self, radius: i32) {
        if self.radius != radius {
            self.radius = radius;
            self.center = None;
        }
    }

    pub fn request_radius(&mut self, radius: i32) {
        self.requested_radius = Some(radius);
    }

    /// Whether the requested radius can be applied now. Growing the view sends chunks again, so changes are spaced out.
    pub fn has_due_radius(&self, tick: i64) -> bool {
        self.requested_radius.is_some_and(|radius| radius == self.radius || tick >= self.radius_locked_until)
    }

    pub fn apply_requested_radius(&mut self, tick: i64) -> Option<i32> {
        if !self.has_due_radius(tick) {
            return None;
        }
        let radius = self.requested_radius.take()?;
        if radius != self.radius {
            self.radius_locked_until = tick + RADIUS_COOLDOWN_TICKS;
            self.set_radius(radius);
        }
        Some(radius)
    }

    pub fn may_hold(&self, dimension: DimensionId, position: IVec3) -> bool {
        if dimension != self.dimension {
            return false;
        }
        let Some((x, z)) = self.center else { return true };
        let radius = self.load_radius();
        ((position.x >> 4) - x).pow(2) + ((position.z >> 4) - z).pow(2) <= radius * radius
    }

    pub fn commit_sent(&mut self, sent: &[(i32, i32)]) {
        self.sent.extend(sent.iter().copied());
        let delivered: HashSet<(i32, i32)> = sent.iter().copied().collect();
        self.pending.retain(|position| !delivered.contains(position));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_radius_change_waits_and_only_the_latest_request_counts() {
        let mut view = ChunkView { radius: 8, ..ChunkView::default() };
        view.request_radius(2);
        assert_eq!(view.apply_requested_radius(10), Some(2));
        for radius in [8, 4, 6] {
            view.request_radius(radius);
            assert_eq!(view.apply_requested_radius(11), None);
        }
        assert_eq!(view.radius, 2);
        assert_eq!(view.apply_requested_radius(10 + RADIUS_COOLDOWN_TICKS), Some(6));
        assert_eq!((view.radius, view.apply_requested_radius(1000)), (6, None));
    }

    #[test]
    fn asking_for_the_current_radius_is_answered_at_once_and_keeps_the_view() {
        let mut view = ChunkView {
            radius: 8,
            center: Some((0, 0)),
            radius_locked_until: 100,
            ..ChunkView::default()
        };
        view.request_radius(8);
        assert_eq!(view.apply_requested_radius(1), Some(8));
        assert_eq!(view.center, Some((0, 0)));
    }

    #[test]
    fn a_view_holds_the_chunks_in_its_load_radius_of_its_dimension() {
        let mut view = ChunkView { radius: 4, ..ChunkView::default() };
        assert!(view.may_hold(DimensionId(0), IVec3::new(10_000, 64, 0)));
        assert!(!view.may_hold(DimensionId(1), IVec3::ZERO));
        view.center = Some((0, 0));
        assert!(view.may_hold(DimensionId(0), IVec3::new(5 * 16 + 15, 64, 0)));
        assert!(!view.may_hold(DimensionId(0), IVec3::new(6 * 16, 64, 0)));
        assert!(view.may_hold(DimensionId(0), IVec3::new(-3 * 16, 0, -3 * 16)));
        assert!(!view.may_hold(DimensionId(0), IVec3::new(-4 * 16, 0, -4 * 16)));
    }
}
