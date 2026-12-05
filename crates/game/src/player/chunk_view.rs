use crate::level::DimensionId;
use bevy_ecs::prelude::Component;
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

    pub fn commit_sent(&mut self, sent: &[(i32, i32)]) {
        for position in sent {
            self.requested.remove(position);
            self.sent.insert(*position);
        }
        let delivered: HashSet<(i32, i32)> = sent.iter().copied().collect();
        self.pending.retain(|position| !delivered.contains(position));
    }
}
