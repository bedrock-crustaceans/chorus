use super::overlay::Write;
use crate::DimensionId;
use bevy_ecs::prelude::Resource;
use glam::IVec3;
use std::collections::VecDeque;
use tracing::debug;

pub const MAX_NEIGHBOR_UPDATES_PER_TICK: usize = 1024;
pub const MAX_NEIGHBOR_UPDATES_PER_CHANGE: usize = 4096;
pub const MAX_NEIGHBOR_DEPTH: u32 = 64;
pub const MAX_QUEUED_NEIGHBOR_UPDATES: usize = 16384;

pub const NEIGHBOR_ORDER: [IVec3; 6] = [IVec3::NEG_X, IVec3::X, IVec3::Z, IVec3::NEG_Z, IVec3::Y, IVec3::NEG_Y];

const UPDATED: usize = NEIGHBOR_ORDER.len() + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeighborUpdate {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub source: IVec3,
    pub depth: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingWrite {
    pub dimension: DimensionId,
    pub(crate) write: Write,
    pub(crate) depth: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeighborStep {
    Update(NeighborUpdate),
    Write(PendingWrite),
}

impl NeighborStep {
    pub fn dimension(&self) -> DimensionId {
        match self {
            Self::Update(update) => update.dimension,
            Self::Write(write) => write.dimension,
        }
    }
}

#[derive(Resource, Default)]
pub struct BlockUpdates {
    changes: VecDeque<(DimensionId, IVec3)>,
    stack: Vec<NeighborStep>,
}

impl BlockUpdates {
    pub fn notify(&mut self, dimension: DimensionId, position: IVec3) {
        if self.len() + UPDATED > MAX_QUEUED_NEIGHBOR_UPDATES {
            debug!("dropping neighbor updates at {position} in dimension {dimension}: queue full");
            return;
        }
        self.changes.push_back((dimension, position));
    }

    pub fn pop(&mut self) -> Option<NeighborStep> {
        while self.stack.is_empty() {
            let (dimension, position) = self.changes.pop_front()?;
            self.push(dimension, position, 0);
        }
        self.stack.pop()
    }

    pub fn len(&self) -> usize {
        self.stack.len() + self.changes.len() * UPDATED
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty() && self.changes.is_empty()
    }

    pub(crate) fn pending(&self) -> usize {
        self.stack.len()
    }

    pub(crate) fn push_writes(&mut self, dimension: DimensionId, writes: &[Write], depth: u32) {
        self.stack.extend(writes.iter().rev().map(|&write| NeighborStep::Write(PendingWrite { dimension, write, depth })));
    }

    pub(crate) fn take_above(&mut self, floor: usize) -> Vec<NeighborStep> {
        self.stack.split_off(floor.min(self.stack.len()))
    }

    pub fn push_step(&mut self, step: NeighborStep) {
        self.stack.push(step);
    }

    pub(crate) fn push(&mut self, dimension: DimensionId, position: IVec3, depth: u32) {
        if depth > MAX_NEIGHBOR_DEPTH {
            debug!("dropping neighbor updates at {position} in dimension {dimension}: chain deeper than {MAX_NEIGHBOR_DEPTH}");
            return;
        }
        if self.stack.len() + UPDATED > MAX_QUEUED_NEIGHBOR_UPDATES {
            debug!("dropping neighbor updates at {position} in dimension {dimension}: queue full");
            return;
        }
        let targets = std::iter::once(position).chain(NEIGHBOR_ORDER.iter().map(|offset| position + offset));
        self.stack.extend(targets.rev().map(|target| {
            NeighborStep::Update(NeighborUpdate {
                dimension,
                position: target,
                source: position,
                depth,
            })
        }));
    }
}
