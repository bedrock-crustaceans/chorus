use crate::level::DimensionId;
use bevy_ecs::prelude::Component;
use glam::IVec3;
use std::collections::{HashSet, VecDeque};

const LOAD_MARGIN: i32 = 1;

#[derive(Component, Default)]
pub struct ChunkView {
    pub(crate) dimension: DimensionId,
    pub(crate) switches: u32,
    pub radius: i32,
    pub center: Option<(i32, i32)>,
    pub pending: VecDeque<(i32, i32)>,
    pub requested: HashSet<(i32, i32)>,
    pub sent: HashSet<(i32, i32)>,
}

impl ChunkView {
    pub fn dimension(&self) -> DimensionId {
        self.dimension
    }

    pub fn load_radius(&self) -> i32 {
        self.radius + LOAD_MARGIN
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
        for position in sent {
            self.requested.remove(position);
            self.sent.insert(*position);
        }
        let delivered: HashSet<(i32, i32)> = sent.iter().copied().collect();
        self.pending.retain(|position| !delivered.contains(position));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
