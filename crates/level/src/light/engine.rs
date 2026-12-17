use super::nibbles::Nibbles;
use super::table::{LightProps, LightTable, MAX_LIGHT};
use crate::chunk::Chunk;
use crate::sub_chunk::SubChunk;
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

pub type ChunkPos = (i32, i32);
pub type Chunks = FxHashMap<ChunkPos, Arc<Chunk>>;

const DIRECTIONS: [IVec3; 6] = [IVec3::NEG_Y, IVec3::Y, IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];
const HORIZONTAL: [IVec3; 4] = [IVec3::NEG_X, IVec3::X, IVec3::NEG_Z, IVec3::Z];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LightLayer {
    Sky,
    Block,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    pub sky: u8,
    pub block: u8,
}

impl Light {
    pub fn brightness(self, sky_darken: u8) -> u8 {
        self.sky.saturating_sub(sky_darken).max(self.block)
    }
}

pub fn step(level: u8, target: LightProps, layer: LightLayer, direction: IVec3) -> u8 {
    if layer == LightLayer::Sky && level == MAX_LIGHT && direction == IVec3::NEG_Y && target.dampening == 0 {
        return MAX_LIGHT;
    }
    level.saturating_sub(target.dampening.max(1))
}

#[derive(Clone, Debug)]
struct ChunkLight {
    sky: Vec<Nibbles>,
    block: Vec<Nibbles>,
}

impl ChunkLight {
    fn new(count: usize) -> Self {
        Self {
            sky: vec![Nibbles::Uniform(0); count],
            block: vec![Nibbles::Uniform(0); count],
        }
    }

    fn layer(&self, layer: LightLayer) -> &[Nibbles] {
        match layer {
            LightLayer::Sky => &self.sky,
            LightLayer::Block => &self.block,
        }
    }

    fn layer_mut(&mut self, layer: LightLayer) -> &mut [Nibbles] {
        match layer {
            LightLayer::Sky => &mut self.sky,
            LightLayer::Block => &mut self.block,
        }
    }

    fn compact(&mut self) {
        self.sky.iter_mut().chain(self.block.iter_mut()).for_each(Nibbles::compact);
    }

    fn allocated_bytes(&self) -> usize {
        self.sky.iter().chain(self.block.iter()).filter(|nibbles| nibbles.is_allocated()).count() * 2048
    }
}

pub struct LightEngine {
    table: Arc<LightTable>,
    has_sky: bool,
    min_y: i32,
    height: i32,
    lit: FxHashMap<ChunkPos, ChunkLight>,
    unlit: VecDeque<ChunkPos>,
    queued: FxHashSet<ChunkPos>,
    changes: Vec<IVec3>,
    increase: VecDeque<(IVec3, u8)>,
    decrease: VecDeque<(IVec3, u8)>,
}

struct Cells<'a> {
    chunks: &'a Chunks,
    table: &'a LightTable,
    lit: &'a mut FxHashMap<ChunkPos, ChunkLight>,
    min_y: i32,
    max_y: i32,
}

impl Cells<'_> {
    fn in_height(&self, pos: IVec3) -> bool {
        pos.y >= self.min_y && pos.y < self.max_y
    }

    fn sub_index(&self, pos: IVec3) -> (usize, usize) {
        let relative = pos.y - self.min_y;
        ((relative >> 4) as usize, SubChunk::index((pos.x & 15) as u8, (relative & 15) as u8, (pos.z & 15) as u8))
    }

    fn props(&self, pos: IVec3) -> LightProps {
        let Some(chunk) = self.chunks.get(&(pos.x >> 4, pos.z >> 4)) else { return LightProps::OPAQUE };
        props_in(chunk, self.table, pos)
    }

    fn get(&self, layer: LightLayer, pos: IVec3) -> Option<u8> {
        if pos.y >= self.max_y {
            return Some(if layer == LightLayer::Sky { MAX_LIGHT } else { 0 });
        }
        if pos.y < self.min_y {
            return None;
        }
        let light = self.lit.get(&(pos.x >> 4, pos.z >> 4))?;
        let (sub, index) = self.sub_index(pos);
        Some(light.layer(layer)[sub].get(index))
    }

    fn set(&mut self, layer: LightLayer, pos: IVec3, value: u8) {
        let (sub, index) = self.sub_index(pos);
        if let Some(light) = self.lit.get_mut(&(pos.x >> 4, pos.z >> 4)) {
            light.layer_mut(layer)[sub].set(index, value);
        }
    }

    fn source(layer: LightLayer, props: LightProps) -> u8 {
        match layer {
            LightLayer::Block => props.emission,
            LightLayer::Sky => 0,
        }
    }

    fn expected(&self, layer: LightLayer, pos: IVec3) -> u8 {
        let props = self.props(pos);
        let mut best = Self::source(layer, props);
        for direction in DIRECTIONS {
            if let Some(level) = self.get(layer, pos - direction) {
                best = best.max(step(level, props, layer, direction));
            }
        }
        best
    }
}

fn props_in(chunk: &Chunk, table: &LightTable, pos: IVec3) -> LightProps {
    let (x, z) = ((pos.x & 15) as u8, (pos.z & 15) as u8);
    props_of(table, chunk.get_block(x, pos.y, z, 0), chunk.get_block(x, pos.y, z, 1))
}

fn props_of(table: &LightTable, primary: Option<i32>, extra: Option<i32>) -> LightProps {
    match (primary, extra) {
        (Some(primary), Some(extra)) => table.combined(primary, extra),
        _ => LightProps::OPAQUE,
    }
}

impl LightEngine {
    pub fn new(table: Arc<LightTable>, has_sky: bool, min_y: i32, height: i32) -> Self {
        Self {
            table,
            has_sky,
            min_y,
            height,
            lit: FxHashMap::default(),
            unlit: VecDeque::new(),
            queued: FxHashSet::default(),
            changes: Vec::new(),
            increase: VecDeque::new(),
            decrease: VecDeque::new(),
        }
    }

    pub fn table(&self) -> &Arc<LightTable> {
        &self.table
    }

    pub fn queue_chunk(&mut self, position: ChunkPos) {
        if self.queued.insert(position) {
            self.unlit.push_back(position);
        }
    }

    pub fn drop_chunk(&mut self, position: ChunkPos) {
        self.lit.remove(&position);
        self.queued.remove(&position);
    }

    pub fn block_changed(&mut self, pos: IVec3) {
        if self.lit.contains_key(&(pos.x >> 4, pos.z >> 4)) {
            self.changes.push(pos);
        }
    }

    pub fn is_lit(&self, position: ChunkPos) -> bool {
        self.lit.contains_key(&position)
    }

    pub fn has_work(&self) -> bool {
        !self.changes.is_empty() || !self.unlit.is_empty()
    }

    pub fn lit_count(&self) -> usize {
        self.lit.len()
    }

    pub fn allocated_bytes(&self) -> usize {
        self.lit.values().map(ChunkLight::allocated_bytes).sum()
    }

    pub fn light(&self, pos: IVec3) -> Option<Light> {
        if pos.y < self.min_y {
            return None;
        }
        if pos.y >= self.min_y + self.height {
            return Some(Light {
                sky: if self.has_sky { MAX_LIGHT } else { 0 },
                block: 0,
            });
        }
        let light = self.lit.get(&(pos.x >> 4, pos.z >> 4))?;
        let relative = pos.y - self.min_y;
        let (sub, index) = ((relative >> 4) as usize, SubChunk::index((pos.x & 15) as u8, (relative & 15) as u8, (pos.z & 15) as u8));
        Some(Light {
            sky: light.sky[sub].get(index),
            block: light.block[sub].get(index),
        })
    }

    pub fn raw_brightness(&self, chunks: &Chunks, pos: IVec3, sky_darken: u8) -> Option<u8> {
        let chunk = chunks.get(&(pos.x >> 4, pos.z >> 4));
        self.raw_brightness_over(chunk.is_some(), pos, sky_darken, |layer| chunk?.get_block((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8, layer))
    }

    pub fn raw_brightness_over(&self, loaded: bool, pos: IVec3, sky_darken: u8, block: impl Fn(usize) -> Option<i32>) -> Option<u8> {
        if pos.y < self.min_y {
            return Some(0);
        }
        if pos.y >= self.min_y + self.height {
            return Some(MAX_LIGHT.saturating_sub(sky_darken));
        }
        if !loaded {
            return Some(MAX_LIGHT);
        }
        if props_of(&self.table, block(0), block(1)).dampening >= MAX_LIGHT {
            return Some(0);
        }
        self.light(pos).map(|light| light.brightness(sky_darken))
    }

    pub fn apply_changes(&mut self, chunks: &Chunks) {
        if self.changes.is_empty() {
            return;
        }
        let changes = std::mem::take(&mut self.changes);
        for &layer in self.layers() {
            for &pos in &changes {
                self.relight_cell(chunks, layer, pos);
            }
            self.propagate_decrease(chunks, layer);
            self.propagate_increase(chunks, layer);
        }
        let mut touched: FxHashSet<ChunkPos> = FxHashSet::default();
        for pos in changes {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    touched.insert(((pos.x >> 4) + dx, (pos.z >> 4) + dz));
                }
            }
        }
        for position in touched {
            if let Some(light) = self.lit.get_mut(&position) {
                light.compact();
            }
        }
    }

    pub fn light_pending(&mut self, chunks: &Chunks, deadline: Option<Instant>) -> usize {
        self.apply_changes(chunks);
        let mut done = 0;
        while let Some(position) = self.unlit.pop_front() {
            self.queued.remove(&position);
            if self.lit.contains_key(&position) {
                continue;
            }
            let Some(chunk) = chunks.get(&position) else { continue };
            self.light_chunk(chunks, position, chunk);
            done += 1;
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                break;
            }
        }
        done
    }

    fn layers(&self) -> &'static [LightLayer] {
        if self.has_sky { &[LightLayer::Sky, LightLayer::Block] } else { &[LightLayer::Block] }
    }

    fn cells<'a>(&'a mut self, chunks: &'a Chunks) -> (Cells<'a>, &'a mut VecDeque<(IVec3, u8)>, &'a mut VecDeque<(IVec3, u8)>) {
        (
            Cells {
                chunks,
                table: &self.table,
                lit: &mut self.lit,
                min_y: self.min_y,
                max_y: self.min_y + self.height,
            },
            &mut self.increase,
            &mut self.decrease,
        )
    }

    fn relight_cell(&mut self, chunks: &Chunks, layer: LightLayer, pos: IVec3) {
        let (mut cells, increase, decrease) = self.cells(chunks);
        if !cells.in_height(pos) {
            return;
        }
        let Some(current) = cells.get(layer, pos) else { return };
        let expected = cells.expected(layer, pos);
        if expected < current {
            decrease.push_back((pos, current));
            cells.set(layer, pos, 0);
        }
        if expected > current {
            cells.set(layer, pos, expected);
            increase.push_back((pos, expected));
        }
    }

    fn propagate_decrease(&mut self, chunks: &Chunks, layer: LightLayer) {
        let (mut cells, increase, decrease) = self.cells(chunks);
        while let Some((pos, removed)) = decrease.pop_front() {
            let props = cells.props(pos);
            let source = Cells::source(layer, props);
            if source > 0 {
                cells.set(layer, pos, source);
                increase.push_back((pos, source));
            }
            if layer == LightLayer::Sky && pos.y == cells.max_y - 1 {
                let from_above = step(MAX_LIGHT, props, layer, IVec3::NEG_Y);
                if from_above > cells.get(layer, pos).unwrap_or(0) {
                    cells.set(layer, pos, from_above);
                    increase.push_back((pos, from_above));
                }
            }
            for direction in DIRECTIONS {
                let next = pos + direction;
                if !cells.in_height(next) {
                    continue;
                }
                let Some(level) = cells.get(layer, next) else { continue };
                if level == 0 {
                    continue;
                }
                let carried = step(removed, cells.props(next), layer, direction);
                if carried > 0 && level <= carried {
                    cells.set(layer, next, 0);
                    decrease.push_back((next, level));
                } else {
                    increase.push_back((next, level));
                }
            }
        }
    }

    fn propagate_increase(&mut self, chunks: &Chunks, layer: LightLayer) {
        let (mut cells, increase, _) = self.cells(chunks);
        while let Some((pos, level)) = increase.pop_front() {
            if cells.get(layer, pos) != Some(level) {
                continue;
            }
            for direction in DIRECTIONS {
                let next = pos + direction;
                if !cells.in_height(next) {
                    continue;
                }
                let Some(current) = cells.get(layer, next) else { continue };
                let value = step(level, cells.props(next), layer, direction);
                if value > current {
                    cells.set(layer, next, value);
                    increase.push_back((next, value));
                }
            }
        }
    }

    fn light_chunk(&mut self, chunks: &Chunks, position: ChunkPos, chunk: &Chunk) {
        let count = chunk.sub_chunk_count();
        self.lit.insert(position, ChunkLight::new(count));
        if self.has_sky {
            self.seed_sky(chunks, position, chunk);
            self.pull_from_neighbours(chunks, position, LightLayer::Sky);
            self.propagate_increase(chunks, LightLayer::Sky);
        }
        self.seed_block(position, chunk);
        self.pull_from_neighbours(chunks, position, LightLayer::Block);
        self.propagate_increase(chunks, LightLayer::Block);
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(light) = self.lit.get_mut(&(position.0 + dx, position.1 + dz)) {
                    light.compact();
                }
            }
        }
    }

    fn column_sky_height(&self, chunk: &Chunk, x: u8, z: u8) -> i32 {
        chunk.column_tops(&self.table, x, z).0
    }

    fn seed_sky(&mut self, chunks: &Chunks, position: ChunkPos, chunk: &Chunk) {
        let mut heights = [0i32; 256];
        for z in 0..16u8 {
            for x in 0..16u8 {
                heights[usize::from(z) * 16 + usize::from(x)] = self.column_sky_height(chunk, x, z);
            }
        }
        let highest = heights.iter().copied().max().unwrap_or(self.min_y);
        let light = self.lit.get_mut(&position).expect("inserted");
        for (sub, nibbles) in light.sky.iter_mut().enumerate() {
            let base = self.min_y + sub as i32 * 16;
            if base >= highest {
                *nibbles = Nibbles::Uniform(MAX_LIGHT);
                continue;
            }
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let height = heights[usize::from(z) * 16 + usize::from(x)];
                    for y in height.max(base)..base + 16 {
                        nibbles.set(SubChunk::index(x, (y - base) as u8, z), MAX_LIGHT);
                    }
                }
            }
        }
        let origin = IVec3::new(position.0 * 16, 0, position.1 * 16);
        let neighbour_height = |x: i32, z: i32| -> Option<i32> {
            if (0..16).contains(&x) && (0..16).contains(&z) {
                return Some(heights[(z * 16 + x) as usize]);
            }
            let world = origin + IVec3::new(x, 0, z);
            let key = (world.x >> 4, world.z >> 4);
            if !self.lit.contains_key(&key) {
                return None;
            }
            let neighbour = chunks.get(&key)?;
            Some(self.column_sky_height(neighbour, (world.x & 15) as u8, (world.z & 15) as u8))
        };
        let mut seeds = Vec::new();
        for z in 0..16i32 {
            for x in 0..16i32 {
                let height = heights[(z * 16 + x) as usize];
                let reach = HORIZONTAL
                    .iter()
                    .filter_map(|direction| neighbour_height(x + direction.x, z + direction.z))
                    .max()
                    .unwrap_or(height)
                    .max(height + 1);
                for y in height..reach.min(self.min_y + self.height) {
                    seeds.push((origin + IVec3::new(x, y, z), MAX_LIGHT));
                }
            }
        }
        self.increase.extend(seeds);
    }

    fn seed_block(&mut self, position: ChunkPos, chunk: &Chunk) {
        let origin = IVec3::new(position.0 * 16, self.min_y, position.1 * 16);
        let mut values = Vec::new();
        let light = self.lit.get_mut(&position).expect("inserted");
        for (sub, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
            values.clear();
            for palette in sub_chunk.layers() {
                palette.extend_values(&mut values);
            }
            if values.iter().all(|value| self.table.get(*value).emission == 0) {
                continue;
            }
            for x in 0..16u8 {
                for z in 0..16u8 {
                    for y in 0..16u8 {
                        let pos = origin + IVec3::new(i32::from(x), sub as i32 * 16 + i32::from(y), i32::from(z));
                        let emission = props_in(chunk, &self.table, pos).emission;
                        if emission > 0 {
                            light.block[sub].set(SubChunk::index(x, y, z), emission);
                            self.increase.push_back((pos, emission));
                        }
                    }
                }
            }
        }
    }

    fn pull_from_neighbours(&mut self, chunks: &Chunks, position: ChunkPos, layer: LightLayer) {
        let (cells, increase, _) = self.cells(chunks);
        let origin = IVec3::new(position.0 * 16, 0, position.1 * 16);
        for direction in HORIZONTAL {
            let key = (position.0 + direction.x, position.1 + direction.z);
            let Some(neighbour) = cells.lit.get(&key) else { continue };
            for (sub, nibbles) in neighbour.layer(layer).iter().enumerate() {
                if nibbles.uniform_value() == Some(0) {
                    continue;
                }
                let base = cells.min_y + sub as i32 * 16;
                for along in 0..16 {
                    for y in base..base + 16 {
                        let (inside, outside) = match (direction.x, direction.z) {
                            (-1, _) => (IVec3::new(0, y, along), IVec3::new(-1, y, along)),
                            (1, _) => (IVec3::new(15, y, along), IVec3::new(16, y, along)),
                            (_, -1) => (IVec3::new(along, y, 0), IVec3::new(along, y, -1)),
                            _ => (IVec3::new(along, y, 15), IVec3::new(along, y, 16)),
                        };
                        let (inside, outside) = (origin + inside, origin + outside);
                        let Some(level) = cells.get(layer, outside) else { continue };
                        if level <= 1 {
                            continue;
                        }
                        if step(level, cells.props(inside), layer, -direction) > cells.get(layer, inside).unwrap_or(MAX_LIGHT) {
                            increase.push_back((outside, level));
                        }
                    }
                }
            }
        }
    }
}
