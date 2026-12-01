use super::component::{Component, MAX_POWER};
use super::inventory::Contents;
use super::table::RedstoneBlocks;
use crate::core::math::enums::block_face::BlockFace;
use crate::level::chunk::Chunk;
use crate::level::generator::dimension::Dimension;
use crate::level::level::Level;
use glam::IVec3;
use std::cell::Cell;

pub const COMPARATOR_SIGNAL_KEY: &str = "OutputSignal";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wires {
    Included,
    Excluded,
}

impl Component {
    pub fn weak_output(&self, toward: BlockFace, wires: Wires) -> u8 {
        match *self {
            Component::Wire(wire) => {
                if wires == Wires::Excluded || wire.power == 0 {
                    return 0;
                }
                match toward {
                    BlockFace::Down => wire.power,
                    BlockFace::Up => 0,
                    horizontal => {
                        let connected = |facing: BlockFace| wire.connection(facing).is_connected();
                        let points_there = wire.is_dot() || (connected(horizontal) && !connected(horizontal.rotate_y_cw()) && !connected(horizontal.rotate_y_ccw()));
                        if points_there { wire.power } else { 0 }
                    }
                }
            }
            Component::Block => MAX_POWER,
            Component::Torch(torch) => {
                if torch.lit && toward != torch.mount {
                    MAX_POWER
                } else {
                    0
                }
            }
            Component::Lever(lever) if lever.on => MAX_POWER,
            Component::Button(button) if button.pressed => MAX_POWER,
            Component::Plate(plate) => plate.power,
            Component::Repeater(repeater) if repeater.powered && toward == repeater.input.get_opposite() => MAX_POWER,
            Component::Observer(observer) if observer.powered && toward == observer.facing.get_opposite() => MAX_POWER,
            Component::Daylight(detector) => detector.power,
            Component::Hook(hook) if hook.powered => MAX_POWER,
            _ => 0,
        }
    }

    pub fn strong_output(&self, toward: BlockFace, wires: Wires) -> u8 {
        match *self {
            Component::Wire(_) => self.weak_output(toward, wires),
            Component::Torch(torch) if torch.lit && toward == BlockFace::Up => MAX_POWER,
            Component::Lever(lever) if lever.on && toward == lever.orientation.mount() => MAX_POWER,
            Component::Button(button) if button.pressed && toward == button.facing.get_opposite() => MAX_POWER,
            Component::Plate(plate) if toward == BlockFace::Down => plate.power,
            Component::Hook(hook) if hook.powered && toward == hook.facing.get_opposite() => MAX_POWER,
            Component::Repeater(_) | Component::Observer(_) => self.weak_output(toward, wires),
            _ => 0,
        }
    }
}

pub struct Grid<'a> {
    pub level: &'a Level,
    pub blocks: &'a RedstoneBlocks,
    pub dimension: i32,
    region: Option<&'a Dimension>,
    recent: Cell<Option<((i32, i32), &'a Chunk)>>,
}

impl<'a> Grid<'a> {
    pub fn new(level: &'a Level, blocks: &'a RedstoneBlocks, dimension: i32) -> Self {
        Self {
            level,
            blocks,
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

    pub fn block(&self, position: IVec3) -> Option<i32> {
        self.chunk((position.x >> 4, position.z >> 4))?
            .get_block((position.x & 0xF) as u8, position.y, (position.z & 0xF) as u8, 0)
    }

    pub fn component(&self, position: IVec3) -> Option<Component> {
        self.block(position).and_then(|block| self.blocks.component(block))
    }

    pub fn is_conductor(&self, position: IVec3) -> bool {
        self.block(position).is_some_and(|block| self.blocks.is_conductor(block))
    }

    pub fn inventory_signal(&self, position: IVec3) -> Option<u8> {
        if matches!(self.component(position), Some(Component::Jukebox)) {
            let record = match self.level.get_block_entity(self.dimension, position.x, position.y, position.z) {
                Some(nbtx::Value::Compound(tag)) => crate::world::jukebox::record_in(tag),
                _ => None,
            };
            return Some(record.and_then(|name| self.blocks.record_signal(name)).unwrap_or(0));
        }
        Contents::read(self.level, self.blocks, self.dimension, position).map(|contents| contents.signal())
    }

    pub fn comparator_signal(&self, position: IVec3) -> u8 {
        match self.level.get_block_entity(self.dimension, position.x, position.y, position.z) {
            Some(nbtx::Value::Compound(tag)) => match tag.get(COMPARATOR_SIGNAL_KEY.as_bytes()) {
                Some(nbtx::Value::Int(signal)) => (*signal).clamp(0, MAX_POWER as i32) as u8,
                _ => 0,
            },
            _ => 0,
        }
    }

    fn weak_output(&self, source: IVec3, component: Component, toward: BlockFace, wires: Wires) -> u8 {
        match component {
            Component::Comparator(comparator) if comparator.lit && toward == comparator.input.get_opposite() => self.comparator_signal(source),
            other => other.weak_output(toward, wires),
        }
    }

    pub fn strong_output(&self, source: IVec3, toward: BlockFace, wires: Wires) -> u8 {
        match self.component(source) {
            Some(Component::Comparator(_)) => self.component(source).map_or(0, |component| self.weak_output(source, component, toward, wires)),
            Some(component) => component.strong_output(toward, wires),
            None => 0,
        }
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
        let weak = self.blocks.component(block).map_or(0, |component| self.weak_output(source, component, toward, wires));
        if weak == MAX_POWER || !self.blocks.is_conductor(block) {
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
