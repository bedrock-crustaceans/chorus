use crate::chunk::Chunk;
use crate::generator::dimension::Dimension;
use crate::light::Chunks;
use crate::tick::{ChunkPos, TickScheduler, chunk_of};
use crate::tick_world::{TickChange, set_block_in};
use glam::IVec3;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Write {
    Block(TickChange),
    Schedule { pos: IVec3, delay: u64, priority: i8, block: Option<i32> },
}

#[derive(Default)]
pub(crate) struct WriteLog {
    writes: Vec<Write>,
    attempts: usize,
}

impl WriteLog {
    pub(crate) fn writes(&self) -> &[Write] {
        &self.writes
    }

    pub(crate) fn clear(&mut self) {
        self.writes.clear();
        self.attempts = 0;
    }

    pub(crate) fn commit(&self, chunks: &mut Chunks, ticks: &mut TickScheduler, changes: &mut Vec<TickChange>) {
        for write in &self.writes {
            match *write {
                Write::Block(TickChange { pos, layer, block, notify }) => {
                    set_block_in(chunks, changes, pos, layer, block, notify);
                }
                Write::Schedule { pos, delay, priority, block } => {
                    ticks.schedule_block(pos, delay, priority, block, |_| true);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum View<'a> {
    Dimension(&'a Dimension),
    Chunk(&'a Chunk),
}

impl<'a> View<'a> {
    fn chunk(&self, (x, z): ChunkPos) -> Option<&'a Chunk> {
        match *self {
            Self::Dimension(dimension) => dimension.get_chunk(x, z),
            Self::Chunk(chunk) => ((chunk.x, chunk.z) == (x, z)).then_some(chunk),
        }
    }

    pub(crate) fn block(&self, pos: IVec3, layer: usize) -> Option<i32> {
        block_of(self.chunk(chunk_of(pos))?, pos, layer)
    }

    fn scheduled_block(&self, pos: IVec3) -> Option<Option<i32>> {
        match self {
            Self::Dimension(dimension) => dimension.scheduled_block(pos),
            Self::Chunk(_) => None,
        }
    }
}

fn block_of(chunk: &Chunk, pos: IVec3, layer: usize) -> Option<i32> {
    chunk.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer)
}

pub(crate) struct Overlay<'a> {
    view: View<'a>,
    log: &'a mut WriteLog,
    last_chunk: Cell<Option<&'a Chunk>>,
}

impl<'a> Overlay<'a> {
    pub(crate) fn new(view: View<'a>, log: &'a mut WriteLog) -> Self {
        Self {
            view,
            log,
            last_chunk: Cell::new(None),
        }
    }

    fn chunk(&self, pos: IVec3) -> Option<&'a Chunk> {
        let position = chunk_of(pos);
        if let Some(chunk) = self.last_chunk.get().filter(|chunk| (chunk.x, chunk.z) == position) {
            return Some(chunk);
        }
        let chunk = self.view.chunk(position)?;
        self.last_chunk.set(Some(chunk));
        Some(chunk)
    }

    pub(crate) fn touched(&self) -> bool {
        self.log.attempts > 0
    }

    pub(crate) fn block(&self, pos: IVec3, layer: usize) -> Option<i32> {
        let written = self.log.writes.iter().rev().find_map(|write| match *write {
            Write::Block(change) if change.pos == pos && change.layer == layer => Some(change.block),
            _ => None,
        });
        written.or_else(|| block_of(self.chunk(pos)?, pos, layer))
    }

    fn scheduled_block(&self, pos: IVec3) -> Option<Option<i32>> {
        let written = self.log.writes.iter().rev().find_map(|write| match *write {
            Write::Schedule { pos: scheduled, block, .. } if scheduled == pos => Some(block),
            _ => None,
        });
        written.or_else(|| self.view.scheduled_block(pos))
    }

    pub(crate) fn raw_brightness(&self, pos: IVec3) -> Option<u8> {
        match self.view {
            View::Dimension(dimension) => dimension.raw_brightness_over(pos, |layer| self.block(pos, layer)),
            View::Chunk(_) => None,
        }
    }

    pub(crate) fn set(&mut self, pos: IVec3, layer: usize, block: i32, notify: bool) -> bool {
        self.log.attempts += 1;
        let current = self.block(pos, layer);
        if current.is_none() || current == Some(block) {
            return false;
        }
        self.log.writes.push(Write::Block(TickChange { pos, layer, block, notify }));
        true
    }

    pub(crate) fn schedule(&mut self, pos: IVec3, delay: u64, priority: i8, block: Option<i32>, supersedes: impl FnOnce(Option<i32>) -> bool) -> bool {
        self.log.attempts += 1;
        if self.scheduled_block(pos).is_some_and(|scheduled| !supersedes(scheduled)) {
            return false;
        }
        self.log.writes.push(Write::Schedule { pos, delay, priority, block });
        true
    }
}
