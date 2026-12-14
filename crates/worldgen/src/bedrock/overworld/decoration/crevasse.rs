use super::super::carver::classes::Classes;
use super::super::carver::trig::{cos, sin};
use super::aquatic::is_solid_blocking;
use super::world::{is_air, is_protected, read};
use crate::shared::blocks::{AIR, BlockId, BlockTable};
use crate::shared::chunk::region::Region;
use crate::shared::rng::mersenne::MersenneTwister;
use glam::IVec3;
use serde_json::Value;
use std::f32::consts::PI;

const ARMS: i32 = 2;
const FULL_TURN: f32 = 6.2831855;
const TURN_DAMPING: f32 = 0.5;
const ANGLE_STEP: f32 = 0.05;
const TAPER_RATE: f32 = 0.6;
const MIN_RADIUS: f32 = 0.5;
const SEARCH_ABOVE: i32 = 4;
const SEARCH_BELOW: i32 = 4;
const SURFACE_PROBE: i32 = 5;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const MAX_STEP: i32 = 1;

const LENGTH: (&str, i32, i32, i32) = ("max_length", 16, 4, 16);
const WIDTH: (&str, i32, i32, i32) = ("max_width", 4, 2, 8);
const FOOTPRINT: (&str, i32, i32, i32) = ("min_footprint", 10, 1, 32);
const CARVE: (&str, (i32, i32), i32, i32) = ("carve_depth", (6, 10), 4, 32);
const FILL: (&str, (i32, i32), i32, i32) = ("fill_depth", (4, 6), 0, 32);
const TWISTINESS_DEFAULT: f32 = 4.0;
const TWISTINESS_MAX: f32 = 16.0;

#[derive(Clone, Copy)]
struct Column {
    x: i32,
    y: i32,
    z: i32,
    block: BlockId,
    depth: i32,
}

#[derive(Debug)]
pub struct Crevasse {
    max_length: i32,
    max_width: i32,
    min_footprint: i32,
    twistiness: f32,
    carve: (i32, i32),
    fill: (i32, i32),
    surface: Option<BlockId>,
    fill_block: Option<BlockId>,
    classes: Classes,
}

fn int(body: &Value, (key, default, low, high): (&str, i32, i32, i32)) -> Option<i32> {
    let Some(value) = body.get(key) else { return Some(default) };
    let value = i32::try_from(value.as_i64()?).ok()?;
    (low..=high).contains(&value).then_some(value)
}

fn range(body: &Value, (key, default, low, high): (&str, (i32, i32), i32, i32)) -> Option<(i32, i32)> {
    let Some(value) = body.get(key) else { return Some(default) };
    let part = |name: &str, fallback: i32| match value.get(name) {
        None => Some(fallback),
        Some(number) => i32::try_from(number.as_i64()?).ok().filter(|number| (low..=high).contains(number)),
    };
    Some((part("range_min", default.0)?, part("range_max", default.1)?))
}

fn twistiness(body: &Value) -> Option<f32> {
    let Some(value) = body.get("twistiness") else { return Some(TWISTINESS_DEFAULT) };
    let value = value.as_f64()? as f32;
    (0.0..=TWISTINESS_MAX).contains(&value).then_some(value)
}

fn block(table: &mut BlockTable, body: &'static Value, key: &str) -> Option<Option<BlockId>> {
    let Some(value) = body.get(key) else { return Some(None) };
    let id = table.name(value.as_str()?);
    Some((id != AIR).then_some(id))
}

fn find(columns: &[Column], x: i32, z: i32) -> Result<usize, usize> {
    columns.binary_search_by(|column| (column.x, column.z).cmp(&(x, z)))
}

fn steep(columns: &[Column], column: &Column) -> bool {
    SIDES
        .iter()
        .any(|(dx, dz)| find(columns, column.x + dx, column.z + dz).is_ok_and(|index| (column.y - columns[index].y).abs() > MAX_STEP))
}

impl Crevasse {
    pub fn parse(table: &mut BlockTable, body: &'static Value) -> Option<Self> {
        Some(Self {
            max_length: int(body, LENGTH)?,
            max_width: int(body, WIDTH)?,
            min_footprint: int(body, FOOTPRINT)?,
            twistiness: twistiness(body)?,
            carve: range(body, CARVE)?,
            fill: range(body, FILL)?,
            surface: block(table, body, "surface_block")?,
            fill_block: block(table, body, "fill_block")?,
            classes: Classes::new(table),
        })
    }

    fn draw(range: (i32, i32), random: &mut MersenneTwister) -> i32 {
        if range.0 >= range.1 { range.0 } else { range.0 + random.next_int_bounded(range.1 - range.0 + 1) }
    }

    fn surface_at(&self, region: &Region, pos: IVec3) -> Option<(i32, BlockId)> {
        let min_y = region.min_y();
        if pos.y + SEARCH_ABOVE < min_y {
            return None;
        }
        let mut previous_empty = is_air(region, IVec3::new(pos.x, pos.y + SURFACE_PROBE, pos.z));
        let bottom = (pos.y - SEARCH_BELOW).max(min_y);
        for y in (bottom..=pos.y + SEARCH_ABOVE).rev() {
            let cell = IVec3::new(pos.x, y, pos.z);
            let found = read(region, cell);
            if previous_empty && is_solid_blocking(region, cell) && self.classes.canyon_replaceable(region.blocks, found) {
                return Some((y, found));
            }
            previous_empty = region.blocks.is_air(found);
        }
        None
    }

    fn carvable_below(&self, region: &Region, x: i32, top: i32, z: i32, count: i32) -> i32 {
        if count < 2 {
            return 0;
        }
        let mut solid = 0;
        while solid < count - 1 {
            let cell = IVec3::new(x, top - 1 - solid, z);
            if !is_solid_blocking(region, cell) || !self.classes.canyon_replaceable(region.blocks, read(region, cell)) {
                break;
            }
            solid += 1;
        }
        solid
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(&self, region: &Region, random: &mut MersenneTwister, origin: IVec3, start: f32, arm: i32, carve: i32, columns: &mut Vec<Column>) {
        let half = self.max_length / 2;
        let mut x = origin.x as f32;
        let mut z = origin.z as f32;
        let mut turn = 0.0f32;
        let mut angle = start * FULL_TURN + arm as f32 * PI;
        let mut search_y = origin.y;
        for step in 0..half {
            x += cos(angle);
            z += sin(angle);
            let gaussian = random.next_float() - random.next_float();
            let wobble = random.next_float();
            turn = turn * TURN_DAMPING + gaussian * wobble * self.twistiness;
            angle += turn * ANGLE_STEP;
            let centre = IVec3::new(x.floor() as i32, search_y, z.floor() as i32);
            let Some((surface_y, _)) = self.surface_at(region, centre) else { continue };
            let taper = 1.0 - (step as f32 / half as f32) * TAPER_RATE;
            let wide = self.max_width as f32 * 0.5 * taper;
            let radius = if wide > MIN_RADIUS { wide } else { MIN_RADIUS };
            let count = (carve as f32 * taper) as i32;
            let extent = radius.ceil() as i32;
            let limit = radius * radius;
            for wx in centre.x - extent..=centre.x + extent {
                for wz in centre.z - extent..=centre.z + extent {
                    let offset = (wx - centre.x) * (wx - centre.x) + (wz - centre.z) * (wz - centre.z);
                    if offset as f32 > limit {
                        continue;
                    }
                    let Err(index) = find(columns, wx, wz) else { continue };
                    let Some((top, block)) = self.surface_at(region, IVec3::new(wx, surface_y, wz)) else { continue };
                    let depth = self.carvable_below(region, wx, top, wz, count);
                    columns.insert(index, Column { x: wx, y: top, z: wz, block, depth });
                }
            }
            search_y = surface_y;
        }
    }

    fn footprint(columns: Vec<Column>, origin: IVec3) -> Option<Vec<Column>> {
        let seed = find(&columns, origin.x, origin.z).ok()?;
        if steep(&columns, &columns[seed]) {
            return None;
        }
        let mut visited = vec![false; columns.len()];
        visited[seed] = true;
        let mut queue = vec![seed];
        let mut next = 0;
        while next < queue.len() {
            let column = columns[queue[next]];
            next += 1;
            for (dx, dz) in SIDES {
                let Ok(index) = find(&columns, column.x + dx, column.z + dz) else { continue };
                if !visited[index] && !steep(&columns, &columns[index]) {
                    visited[index] = true;
                    queue.push(index);
                }
            }
        }
        Some(columns.into_iter().zip(visited).filter_map(|(column, kept)| kept.then_some(column)).collect())
    }

    fn liquid_beside(region: &Region, pos: IVec3) -> bool {
        SIDES.iter().any(|(dx, dz)| region.blocks.entry(read(region, IVec3::new(pos.x + dx, pos.y, pos.z + dz))).liquid)
    }

    fn put(region: &mut Region, pos: IVec3, block: BlockId) {
        if !is_protected(region, pos) {
            region.set(pos, block);
        }
    }

    fn seal(region: &mut Region, columns: &[Column], column: &Column, pos: IVec3, block: BlockId) {
        for (dx, dz) in SIDES {
            let side = IVec3::new(pos.x + dx, pos.y, pos.z + dz);
            if is_solid_blocking(region, side) {
                continue;
            }
            if let Ok(index) = find(columns, side.x, side.z) {
                let neighbour = columns[index];
                if neighbour.y >= pos.y && neighbour.y - neighbour.depth <= pos.y {
                    continue;
                }
            }
            if region.blocks.same_kind(read(region, side), block) {
                continue;
            }
            Self::put(region, side, column.block);
        }
    }

    fn carve_column(&self, region: &mut Region, columns: &[Column], column: &Column, fill_level: i32) {
        let bottom = column.y - column.depth;
        let top = IVec3::new(column.x, column.y, column.z);
        let mut carved = true;
        match self.fill_block {
            None => {
                if Self::liquid_beside(region, top) {
                    carved = false;
                } else {
                    for y in (bottom..=column.y).rev() {
                        let pos = top.with_y(y);
                        if y != column.y && Self::liquid_beside(region, pos) {
                            break;
                        }
                        Self::seal(region, columns, column, pos, AIR);
                        Self::put(region, pos, AIR);
                    }
                }
            }
            Some(fill) => {
                for y in (bottom..=column.y).rev() {
                    let pos = top.with_y(y);
                    if y > fill_level {
                        if Self::liquid_beside(region, pos) {
                            carved = y != column.y;
                            break;
                        }
                        Self::seal(region, columns, column, pos, AIR);
                        Self::put(region, pos, AIR);
                    } else {
                        Self::seal(region, columns, column, pos, fill);
                        Self::put(region, pos, fill);
                        if y == bottom {
                            let below = pos - IVec3::Y;
                            if !is_solid_blocking(region, below) && !region.blocks.same_kind(read(region, below), fill) {
                                Self::put(region, below, column.block);
                            }
                        }
                    }
                }
            }
        }
        if let Some(surface) = self.surface
            && carved
            && read(region, top) != surface
        {
            Self::put(region, top, surface);
        }
    }

    pub fn place(&self, region: &mut Region, random: &mut MersenneTwister, pos: IVec3) -> bool {
        let carve = Self::draw(self.carve, random);
        if pos.y <= carve + region.min_y() {
            return false;
        }
        let start = random.next_float();
        let fill = Self::draw(self.fill, random);
        let mut columns = Vec::new();
        for arm in 0..ARMS {
            self.walk(region, random, pos, start, arm, carve, &mut columns);
        }
        let Some(columns) = Self::footprint(columns, pos) else { return false };
        if (columns.len() as i32) < self.min_footprint {
            return false;
        }
        let lowest = columns.iter().map(|column| column.y).min().unwrap_or(pos.y);
        let fill_level = (lowest - 1).min(pos.y - fill);
        for column in &columns {
            self.carve_column(region, &columns, column, fill_level);
        }
        true
    }
}
