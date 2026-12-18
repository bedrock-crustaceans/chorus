use super::inventory::{BlockEntityStore, Contents};
use super::signal::{INERT, MAX_POWER, Signal, WireState};
use super::table::RedstoneBlocks;
use crate::block::BlockId;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_registry::ItemRegistry;
use crate::item::recipe_registry::RecipeRegistry;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::level::chunk::Chunk;
use crate::level::generator::dimension::Dimension;
use crate::registry::block_registry::BlockRegistry;
use glam::IVec3;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wires {
    Included,
    Excluded,
}

#[derive(Clone, Copy)]
pub struct Registries<'a> {
    pub signals: &'a RedstoneBlocks,
    pub blocks: &'a BlockRegistry,
    pub items: &'a ItemRegistry,
    pub recipes: &'a RecipeRegistry,
}

pub struct Grid<'a> {
    pub level: &'a dyn DimensionAccess,
    pub containers: &'a dyn BlockEntityStore,
    pub blocks: &'a RedstoneBlocks,
    pub registries: Registries<'a>,
    pub dimension: DimensionId,
    region: Option<&'a Dimension>,
    recent: Cell<Option<((i32, i32), &'a Chunk)>>,
}

impl<'a> Grid<'a> {
    pub fn new(level: &'a dyn DimensionAccess, containers: &'a dyn BlockEntityStore, registries: Registries<'a>, dimension: DimensionId) -> Self {
        Self {
            level,
            containers,
            blocks: registries.signals,
            registries,
            dimension,
            region: level.dimension(dimension),
            recent: Cell::new(None),
        }
    }

    fn chunk(&self, key: (i32, i32)) -> Option<&'a Chunk> {
        if let Some((cached, chunk)) = self.recent.get()
            && cached == key
        {
            return Some(chunk);
        }
        let chunk = self.region?.get_chunk(key.0, key.1)?;
        self.recent.set(Some((key, chunk)));
        Some(chunk)
    }

    pub fn block(&self, position: IVec3) -> Option<BlockId> {
        self.chunk((position.x >> 4, position.z >> 4))?
            .get_block((position.x & 0xF) as u8, position.y, (position.z & 0xF) as u8, 0)
            .map(BlockId)
    }

    pub fn is_conductor(&self, position: IVec3) -> bool {
        self.signal(position).conducts
    }

    pub fn wire(&self, position: IVec3) -> Option<WireState> {
        let signal = self.signal(position);
        signal.is_wire().then_some(signal.wire)
    }

    pub fn analog_output(&self, position: IVec3) -> Option<u8> {
        if let Some(level) = self.blocks.signals().analog(self, position) {
            return Some(level);
        }
        Contents::read(self.level, self.containers, self.registries.blocks, self.dimension, position).map(|contents| contents.signal(self.registries.items))
    }

    pub fn comparator_signal(&self, position: IVec3) -> u8 {
        self.containers.comparator_output(self.dimension, position).map_or(0, |signal| signal.clamp(0, MAX_POWER as i32) as u8)
    }

    pub fn signal(&self, position: IVec3) -> &'a Signal {
        match self.block(position) {
            Some(block) => self.blocks.signals().get(block),
            None => &INERT,
        }
    }

    fn emission_level(&self, position: IVec3) -> u8 {
        if let Some(level) = self.blocks.signals().emission(self, position) {
            return level;
        }
        self.containers.emitted(self.dimension, position).map_or(0, |emission| emission.level)
    }

    fn output(&self, source: IVec3, signal: &Signal, toward: BlockFace, wires: Wires, values: &[u8; 6], emits: bool) -> u8 {
        if signal.stores_toward(toward) {
            return self.comparator_signal(source);
        }
        if emits {
            return self.emission_level(source);
        }
        if wires == Wires::Excluded && signal.is_wire() {
            return 0;
        }
        values[toward.get_index()]
    }

    pub fn weak_output(&self, source: IVec3, toward: BlockFace, wires: Wires) -> u8 {
        let signal = self.signal(source);
        self.output(source, signal, toward, wires, &signal.weak, signal.emits_weakly_toward(toward))
    }

    pub fn strong_output(&self, source: IVec3, toward: BlockFace, wires: Wires) -> u8 {
        let signal = self.signal(source);
        self.output(source, signal, toward, wires, &signal.strong, signal.emits_strongly_toward(toward))
    }

    pub fn strong_received(&self, position: IVec3, wires: Wires) -> u8 {
        BlockFace::ALL
            .into_iter()
            .map(|side| self.strong_output(side.step(position), side.get_opposite(), wires))
            .max()
            .unwrap_or(0)
    }

    pub fn emitted(&self, source: IVec3, toward: BlockFace, wires: Wires) -> u8 {
        let Some(block) = self.block(source) else {
            return 0;
        };
        let signal = self.blocks.signals().get(block);
        let weak = self.output(source, signal, toward, wires, &signal.weak, signal.emits_weakly_toward(toward));
        if weak == MAX_POWER || !signal.conducts {
            return weak;
        }
        weak.max(self.strong_received(source, wires))
    }

    pub fn received_from(&self, position: IVec3, side: BlockFace, wires: Wires) -> u8 {
        self.emitted(side.step(position), side.get_opposite(), wires)
    }

    pub fn received(&self, position: IVec3, wires: Wires) -> u8 {
        BlockFace::ALL.into_iter().map(|side| self.received_from(position, side, wires)).max().unwrap_or(0)
    }

    pub fn is_powered(&self, position: IVec3) -> bool {
        BlockFace::ALL.into_iter().any(|side| self.received_from(position, side, Wires::Included) > 0)
    }
}
