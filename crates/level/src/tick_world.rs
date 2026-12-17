use crate::light::Chunks;
use crate::tick::{TickArea, TickGate};
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use glam::IVec3;
use rustc_hash::FxHashSet;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickChange {
    pub pos: IVec3,
    pub layer: usize,
    pub block: i32,
    pub notify: bool,
}

pub(crate) fn chunk_is_tickable(chunks: &Chunks, area: &TickArea, cx: i32, cz: i32) -> bool {
    chunks.contains_key(&(cx, cz)) && area.contains((cx, cz)) && (-1..=1).all(|dx| (-1..=1).all(|dz| chunks.contains_key(&(cx + dx, cz + dz))))
}

pub(crate) fn block_in(chunks: &Chunks, pos: IVec3, layer: usize) -> Option<i32> {
    chunks.get(&(pos.x >> 4, pos.z >> 4))?.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockSwap {
    pub pos: IVec3,
    pub old: i32,
}

#[derive(Default)]
pub(crate) struct BlockSwaps {
    pub blocks: Arc<FxHashSet<i32>>,
    pub swaps: Vec<BlockSwap>,
}

impl BlockSwaps {
    pub(crate) fn record(&mut self, pos: IVec3, layer: usize, old: Option<i32>, new: i32) {
        if layer == 0
            && let Some(old) = old
            && (self.blocks.contains(&old) || self.blocks.contains(&new))
        {
            self.swaps.push(BlockSwap { pos, old });
        }
    }
}

pub(crate) fn set_block_in(chunks: &mut Chunks, changes: &mut Vec<TickChange>, swaps: &mut BlockSwaps, pos: IVec3, layer: usize, block: i32, notify: bool) -> bool {
    let Some(chunk) = chunks.get_mut(&(pos.x >> 4, pos.z >> 4)) else { return false };
    let (x, z) = ((pos.x & 15) as u8, (pos.z & 15) as u8);
    let old = chunk.get_block(x, pos.y, z, layer);
    if old == Some(block) {
        return false;
    }
    let changed = Arc::make_mut(chunk).set_block(x, pos.y, z, layer, block);
    if changed {
        swaps.record(pos, layer, old, block);
        changes.push(TickChange { pos, layer, block, notify });
    }
    changed
}

pub(crate) fn supersedes(registry: &BlockRegistry, scheduled: Option<i32>, block: Option<i32>) -> bool {
    scheduled.zip(block).is_some_and(|(scheduled, block)| !registry.same_block_type(BlockId(scheduled), BlockId(block)))
}

pub(crate) struct Gate<'a> {
    pub chunks: &'a Chunks,
    pub area: &'a TickArea,
}

impl TickGate for Gate<'_> {
    fn is_loaded(&self, pos: IVec3) -> bool {
        self.chunks.contains_key(&(pos.x >> 4, pos.z >> 4))
    }

    fn can_tick(&self, pos: IVec3) -> bool {
        chunk_is_tickable(self.chunks, self.area, pos.x >> 4, pos.z >> 4)
    }
}
