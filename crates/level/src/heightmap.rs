use crate::chunk::Chunk;
use crate::light::LightTable;
use std::sync::atomic::{AtomicU32, Ordering};

pub const COLUMNS: usize = 256;

pub type Heights = [i16; COLUMNS];

const STALE: u32 = u32::MAX;

pub struct HeightCache {
    columns: Box<[AtomicU32; COLUMNS]>,
}

impl HeightCache {
    pub fn new() -> Self {
        Self {
            columns: Box::new(std::array::from_fn(|_| AtomicU32::new(STALE))),
        }
    }

    pub fn invalidate(&mut self, index: usize) {
        *self.columns[index].get_mut() = STALE;
    }

    pub fn invalidate_all(&mut self) {
        self.columns.iter_mut().for_each(|column| *column.get_mut() = STALE);
    }

    pub fn stale_columns(&self) -> usize {
        self.columns.iter().filter(|column| column.load(Ordering::Relaxed) == STALE).count()
    }

    pub fn resolve(&self, chunk: &Chunk, table: &LightTable, index: usize) -> (i16, i16) {
        let packed = self.columns[index].load(Ordering::Relaxed);
        if packed != STALE {
            return ((packed >> 16) as i16, packed as u16 as i16);
        }
        let (light, render) = column_tops(chunk, table, (index & 15) as u8, (index >> 4) as u8);
        let (light, render) = ((light - chunk.min_y()) as i16, (render - chunk.min_y()) as i16);
        self.columns[index].store(u32::from(light as u16) << 16 | u32::from(render as u16), Ordering::Relaxed);
        (light, render)
    }
}

impl Default for HeightCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for HeightCache {
    fn clone(&self) -> Self {
        Self {
            columns: Box::new(std::array::from_fn(|index| AtomicU32::new(self.columns[index].load(Ordering::Relaxed)))),
        }
    }
}

pub fn column_tops(chunk: &Chunk, table: &LightTable, x: u8, z: u8) -> (i32, i32) {
    let min_y = chunk.min_y();
    let light = scan(chunk, table, x, z, min_y + chunk.sub_chunks().len() as i32 * 16 - 1, true);
    let render = scan(chunk, table, x, z, light - 1, false);
    (light, render)
}

fn scan(chunk: &Chunk, table: &LightTable, x: u8, z: u8, mut y: i32, water_stops: bool) -> i32 {
    let min_y = chunk.min_y();
    let sub_chunks = chunk.sub_chunks();
    let stops = |block: i32| table.get(block).dampening > 0 && (water_stops || !table.is_water(block));
    while y >= min_y {
        let sub = &sub_chunks[((y - min_y) >> 4) as usize];
        if sub.is_all_air() && table.get(sub.air_id()).dampening == 0 {
            y = ((y - min_y) & !15) + min_y - 1;
            continue;
        }
        let (primary, extra) = (chunk.get_block(x, y, z, 0), chunk.get_block(x, y, z, 1));
        if primary.zip(extra).is_none_or(|(primary, extra)| stops(primary) || stops(extra)) {
            return y + 1;
        }
        y -= 1;
    }
    min_y
}

pub fn compute(chunk: &Chunk, table: &LightTable) -> Heights {
    compute_with_render(chunk, table).0
}

pub fn compute_with_render(chunk: &Chunk, table: &LightTable) -> (Heights, Heights) {
    let (mut light, mut render) = ([0; COLUMNS], [0; COLUMNS]);
    for index in 0..COLUMNS {
        let (top, rendered) = column_tops(chunk, table, (index & 15) as u8, (index >> 4) as u8);
        light[index] = (top - chunk.min_y()) as i16;
        render[index] = (rendered - chunk.min_y()) as i16;
    }
    (light, render)
}

#[derive(Debug, PartialEq, Eq)]
pub enum SubChunkHeights {
    TooHigh,
    TooLow,
    Data(Box<[i8; COLUMNS]>),
}

pub fn for_sub_chunk(heights: &Heights, min_y: i32, sub_y: i8) -> SubChunkHeights {
    let base = i32::from(sub_y) * 16 - min_y;
    let mut relative = Box::new([0i8; COLUMNS]);
    let (mut above, mut below) = (0, 0);
    for (slot, height) in relative.iter_mut().zip(heights.iter()) {
        let value = i32::from(*height) - base;
        *slot = if value < 0 {
            below += 1;
            -1
        } else if value > 15 {
            above += 1;
            16
        } else {
            value as i8
        };
    }
    if above == COLUMNS {
        SubChunkHeights::TooHigh
    } else if below == COLUMNS {
        SubChunkHeights::TooLow
    } else {
        SubChunkHeights::Data(relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform(top_exclusive: i16) -> Heights {
        [top_exclusive; COLUMNS]
    }

    fn registry() -> chorus_block::block_registry::BlockRegistry {
        let mut registry = chorus_block::block_registry::BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn heights_stop_at_the_first_block_that_dampens_light() {
        let registry = registry();
        let table = LightTable::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        let air = id("minecraft:air");
        let height_over_stone = |identifier: &str| {
            let mut chunk = Chunk::new(0, 0, -4, 24, air.raw(), 1);
            chunk.set_block(0, 10, 0, 0, id("minecraft:stone").raw());
            chunk.set_block(0, 40, 0, 0, id(identifier).raw());
            compute(&chunk, &table)[0]
        };
        for identifier in [
            "minecraft:air",
            "minecraft:glass",
            "minecraft:glass_pane",
            "minecraft:blue_stained_glass",
            "minecraft:torch",
            "minecraft:poppy",
            "minecraft:short_grass",
            "minecraft:light_block_15",
            "minecraft:wooden_door",
        ] {
            assert_eq!(height_over_stone(identifier), 75, "{identifier}");
        }
        for identifier in [
            "minecraft:stone",
            "minecraft:oak_leaves",
            "minecraft:water",
            "minecraft:lava",
            "minecraft:ice",
            "minecraft:tinted_glass",
            "minecraft:oak_slab",
            "minecraft:grass_block",
        ] {
            assert_eq!(height_over_stone(identifier), 105, "{identifier}");
        }
        let empty = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        assert!(compute(&empty, &table).iter().all(|height| *height == 0));
    }

    #[test]
    fn render_heights_look_through_water() {
        let registry = registry();
        let table = LightTable::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap().raw();
        let mut chunk = Chunk::new(0, 0, -4, 24, id("minecraft:air"), 1);
        chunk.set_block(0, 10, 0, 0, id("minecraft:stone"));
        for y in 11..=20 {
            chunk.set_block(0, y, 0, 0, id("minecraft:water"));
        }
        let (light, render) = compute_with_render(&chunk, &table);
        assert_eq!((light[0], render[0]), (85, 75));
    }

    #[test]
    fn cached_heights_match_a_fresh_compute_after_edits() {
        let registry = registry();
        let table = LightTable::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap().raw();
        let mut chunk = Chunk::new(0, 0, -4, 24, id("minecraft:air"), 1);
        chunk.set_block(0, 10, 0, 0, id("minecraft:stone"));
        assert_eq!(chunk.heights(&table), compute_with_render(&chunk, &table));
        for y in 11..=20 {
            chunk.set_block(0, y, 0, 0, id("minecraft:water"));
        }
        chunk.set_block(15, 100, 15, 1, id("minecraft:stone"));
        chunk.set_block(0, 10, 0, 0, id("minecraft:air"));
        let (light, render) = chunk.heights(&table);
        assert_eq!((light, render), compute_with_render(&chunk, &table));
        assert_eq!((light[0], render[0]), (85, 0));
        assert_eq!(light[255], 165);
        assert_eq!(chunk.column_tops(&table, 15, 15), (101, 101));
    }

    #[test]
    fn only_edited_columns_are_recomputed() {
        let registry = registry();
        let table = LightTable::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap().raw();
        let mut chunk = Chunk::new(0, 0, -4, 24, id("minecraft:air"), 1);
        assert_eq!(chunk.stale_height_columns(), COLUMNS);
        chunk.heights(&table);
        assert_eq!(chunk.stale_height_columns(), 0);
        chunk.set_block(3, 40, 5, 0, id("minecraft:air"));
        assert_eq!(chunk.stale_height_columns(), 0);
        chunk.set_block(3, 40, 5, 0, id("minecraft:stone"));
        chunk.set_block(3, 41, 5, 0, id("minecraft:stone"));
        chunk.set_block(9, 40, 5, 1, id("minecraft:water"));
        assert_eq!(chunk.stale_height_columns(), 2);
        chunk.column_tops(&table, 3, 5);
        assert_eq!(chunk.stale_height_columns(), 1);
        let (light, _) = chunk.heights(&table);
        assert_eq!(chunk.stale_height_columns(), 0);
        assert_eq!(light[5 * 16 + 3], 106);
        assert_eq!(chunk.clone().stale_height_columns(), 0);
        chunk.get_sub_chunk_mut(0);
        assert_eq!(chunk.stale_height_columns(), COLUMNS);
    }

    #[test]
    fn column_above_sub_chunk_is_too_high() {
        assert_eq!(for_sub_chunk(&uniform(100), -64, 0), SubChunkHeights::TooHigh);
    }

    #[test]
    fn column_below_sub_chunk_is_too_low() {
        assert_eq!(for_sub_chunk(&uniform(64), -64, 4), SubChunkHeights::TooLow);
        assert_eq!(for_sub_chunk(&uniform(0), -64, -3), SubChunkHeights::TooLow);
        assert!(matches!(for_sub_chunk(&uniform(0), -64, -4), SubChunkHeights::Data(_)), "a column ending just below counts as data");
    }

    #[test]
    fn heights_inside_are_relative_to_sub_chunk() {
        let mut heights = uniform(100);
        heights[17] = 70;
        let SubChunkHeights::Data(data) = for_sub_chunk(&heights, -64, 0) else { panic!("expected data") };
        assert_eq!(data[17], 6);
        assert_eq!(data[0], 16);
    }

    #[test]
    fn top_block_on_sub_chunk_edges() {
        assert_eq!(for_sub_chunk(&uniform(80), -64, 0), SubChunkHeights::TooHigh);
        let SubChunkHeights::Data(data) = for_sub_chunk(&uniform(79), -64, 0) else {
            panic!("expected data")
        };
        assert!(data.iter().all(|value| *value == 15));
        let SubChunkHeights::Data(data) = for_sub_chunk(&uniform(64), -64, 0) else {
            panic!("expected data")
        };
        assert!(data.iter().all(|value| *value == 0));
        assert_eq!(for_sub_chunk(&uniform(64), -64, 1), SubChunkHeights::TooLow);
    }
}
