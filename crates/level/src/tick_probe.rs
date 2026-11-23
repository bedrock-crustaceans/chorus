use crate::chunk::Chunk;
use crate::tick_world::ticking_block;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::tick::{DimensionInfo, TickContext, TickWorld};
use glam::IVec3;

struct ProbeWorld<'a> {
    chunk: &'a Chunk,
    registry: &'a BlockRegistry,
    wrote: bool,
    scheduled: bool,
}

impl TickWorld for ProbeWorld<'_> {
    fn registry(&self) -> &BlockRegistry {
        self.registry
    }

    fn get_block(&self, pos: IVec3, layer: usize) -> Option<i32> {
        if (pos.x >> 4, pos.z >> 4) != (self.chunk.x, self.chunk.z) {
            return None;
        }
        self.chunk.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer)
    }

    fn set_block(&mut self, _pos: IVec3, _layer: usize, _block: i32) -> bool {
        self.wrote = true;
        true
    }

    fn schedule(&mut self, _pos: IVec3, _delay: u64) -> bool {
        self.scheduled = true;
        true
    }
}

pub struct TickProbe<'a> {
    world: ProbeWorld<'a>,
    dimension: &'a DimensionInfo,
}

impl<'a> TickProbe<'a> {
    pub fn new(chunk: &'a Chunk, registry: &'a BlockRegistry, dimension: &'a DimensionInfo) -> Self {
        Self {
            world: ProbeWorld {
                chunk,
                registry,
                wrote: false,
                scheduled: false,
            },
            dimension,
        }
    }

    pub fn is_active(&mut self, pos: IVec3) -> bool {
        let (local_x, local_z) = (pos.x & 15, pos.z & 15);
        if !(1..=14).contains(&local_x) || !(1..=14).contains(&local_z) {
            return true;
        }
        let Some((here, behavior)) = ticking_block(&self.world, pos) else {
            return false;
        };
        if behavior.persists() {
            return true;
        }
        self.world.wrote = false;
        self.world.scheduled = false;
        let mut random = 0;
        behavior.tick(&mut TickContext::new(&mut self.world, self.dimension, pos, here, &mut random));
        self.world.wrote || self.world.scheduled
    }
}
