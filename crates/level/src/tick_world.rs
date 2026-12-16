use crate::chunk::Chunk;
use crate::light::LightEngine;
use crate::tick::{ChunkPos, TickArea, TickGate, TickScheduler};
use atomicow::CowArc;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::tick::{DimensionInfo, RandomTickComponent, TickBehavior, TickComponent, TickContext, TickKind, TickWorld, splitmix64};
use glam::IVec3;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickChange {
    pub pos: IVec3,
    pub layer: usize,
    pub block: i32,
    pub notify: bool,
}

pub(crate) type Chunks = HashMap<ChunkPos, Arc<Chunk>>;

pub(crate) fn chunk_is_tickable(chunks: &Chunks, area: &TickArea, cx: i32, cz: i32) -> bool {
    chunks.contains_key(&(cx, cz)) && area.contains((cx, cz)) && (-1..=1).all(|dx| (-1..=1).all(|dz| chunks.contains_key(&(cx + dx, cz + dz))))
}

pub(crate) fn ticking_block(world: &dyn TickWorld, pos: IVec3) -> Option<(i32, CowArc<'static, dyn TickBehavior>)> {
    scheduled_block(world, pos, None)
}

fn scheduled_block(world: &dyn TickWorld, pos: IVec3, scheduled: Option<i32>) -> Option<(i32, CowArc<'static, dyn TickBehavior>)> {
    let registry = world.registry();
    (0..2).find_map(|layer| {
        let block = world.get_block(pos, layer)?;
        if scheduled.is_some_and(|scheduled| !registry.same_block_type(BlockId(scheduled), BlockId(block))) {
            return None;
        }
        registry.component::<TickComponent>(BlockId(block)).map(|component| (block, component.behavior.clone()))
    })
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

pub(crate) struct ChunkWorld<'a> {
    pub chunks: &'a mut Chunks,
    pub ticks: &'a mut TickScheduler,
    pub registry: &'a BlockRegistry,
    pub dimension: &'a DimensionInfo,
    pub changes: &'a mut Vec<TickChange>,
    pub notify: bool,
    pub light: Option<(&'a LightEngine, u8)>,
}

impl<'a> ChunkWorld<'a> {
    pub fn new(chunks: &'a mut Chunks, ticks: &'a mut TickScheduler, registry: &'a BlockRegistry, dimension: &'a DimensionInfo, changes: &'a mut Vec<TickChange>) -> Self {
        Self {
            chunks,
            ticks,
            registry,
            dimension,
            changes,
            notify: true,
            light: None,
        }
    }

    pub fn with_light(mut self, light: Option<&'a LightEngine>, sky_darken: u8) -> Self {
        self.light = light.map(|light| (light, sky_darken));
        self
    }

    pub fn run_due(&mut self, random: &mut u64, skipped: &[TickKind]) {
        let mut index = 0;
        while let Some(tick) = self.ticks.due_at(index) {
            index += 1;
            let Some((block, behavior)) = scheduled_block(self, tick.pos, tick.block).filter(|(_, behavior)| !skipped.contains(&behavior.kind())) else {
                continue;
            };
            self.notify = behavior.updates_neighbours();
            let mut seed = splitmix64(random);
            let dimension = self.dimension;
            behavior.tick(&mut TickContext::new(self, dimension, tick.pos, block, &mut seed));
        }
    }

    pub fn random_tick(&mut self, pos: IVec3, random: &mut u64) {
        let Some(block) = self.get_block(pos, 0) else { return };
        let registry = self.registry;
        let Some(component) = registry.component::<RandomTickComponent>(BlockId(block)) else { return };
        let behavior = component.behavior.clone();
        self.notify = registry.component::<TickComponent>(BlockId(block)).is_none_or(|ticking| ticking.behavior.updates_neighbours());
        let mut seed = splitmix64(random);
        let dimension = self.dimension;
        behavior.random_tick(&mut TickContext::new(self, dimension, pos, block, &mut seed));
    }
}

impl TickWorld for ChunkWorld<'_> {
    fn registry(&self) -> &BlockRegistry {
        self.registry
    }

    fn get_block(&self, pos: IVec3, layer: usize) -> Option<i32> {
        self.chunks.get(&(pos.x >> 4, pos.z >> 4))?.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer)
    }

    fn set_block(&mut self, pos: IVec3, layer: usize, block: i32) -> bool {
        let Some(chunk) = self.chunks.get_mut(&(pos.x >> 4, pos.z >> 4)) else { return false };
        if chunk.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer) == Some(block) {
            return false;
        }
        let changed = Arc::make_mut(chunk).set_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer, block);
        if changed {
            self.changes.push(TickChange {
                pos,
                layer,
                block,
                notify: self.notify,
            });
        }
        changed
    }

    fn raw_brightness(&self, pos: IVec3) -> Option<u8> {
        let (light, sky_darken) = self.light?;
        light.raw_brightness(self.chunks, pos, sky_darken)
    }

    fn schedule(&mut self, pos: IVec3, delay: u64) -> bool {
        let block = ticking_block(self, pos).map(|(block, _)| block);
        let registry = self.registry;
        self.ticks.schedule_block(pos, delay, 0, block, |scheduled| supersedes(registry, scheduled, block))
    }
}
