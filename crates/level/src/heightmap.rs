use crate::chunk::Chunk;
use crate::light::LightTable;

pub const COLUMNS: usize = 256;

pub type Heights = [i16; COLUMNS];

pub fn column_top(chunk: &Chunk, table: &LightTable, x: u8, z: u8) -> i32 {
    let min_y = chunk.min_y();
    let sub_chunks = chunk.sub_chunks();
    let mut y = min_y + sub_chunks.len() as i32 * 16 - 1;
    while y >= min_y {
        let sub = &sub_chunks[((y - min_y) >> 4) as usize];
        if sub.is_all_air() && table.get(sub.air_id()).dampening == 0 {
            y = ((y - min_y) & !15) + min_y - 1;
            continue;
        }
        let (primary, extra) = (chunk.get_block(x, y, z, 0), chunk.get_block(x, y, z, 1));
        if primary.zip(extra).is_none_or(|(primary, extra)| table.combined(primary, extra).dampening > 0) {
            return y + 1;
        }
        y -= 1;
    }
    min_y
}

pub fn compute(chunk: &Chunk, table: &LightTable) -> Heights {
    let mut heights = [0; COLUMNS];
    for (index, height) in heights.iter_mut().enumerate() {
        *height = (column_top(chunk, table, (index & 15) as u8, (index >> 4) as u8) - chunk.min_y()) as i16;
    }
    heights
}

#[derive(Debug, PartialEq, Eq)]
pub enum SubChunkHeights {
    TooHigh,
    TooLow,
    Data(Box<[i8; COLUMNS]>),
}

pub fn for_sub_chunk(heights: &Heights, min_y: i32, sub_y: i8) -> SubChunkHeights {
    let base = i32::from(sub_y) * 16;
    let mut relative = Box::new([0i8; COLUMNS]);
    let mut above = 0;
    let mut below = 0;
    for (slot, height) in relative.iter_mut().zip(heights.iter()) {
        let top = i32::from(*height) + min_y - 1 - base;
        *slot = if top < 0 {
            below += 1;
            -1
        } else if top > 15 {
            above += 1;
            15
        } else {
            top as i8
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
    fn column_above_sub_chunk_is_too_high() {
        assert_eq!(for_sub_chunk(&uniform(100), -64, 0), SubChunkHeights::TooHigh);
    }

    #[test]
    fn column_below_sub_chunk_is_too_low() {
        assert_eq!(for_sub_chunk(&uniform(64), -64, 4), SubChunkHeights::TooLow);
        assert_eq!(for_sub_chunk(&uniform(0), -64, -4), SubChunkHeights::TooLow);
    }

    #[test]
    fn heights_inside_are_relative_to_sub_chunk() {
        let mut heights = uniform(100);
        heights[17] = 70;
        let SubChunkHeights::Data(data) = for_sub_chunk(&heights, -64, 0) else { panic!("expected data") };
        assert_eq!(data[17], 5);
        assert_eq!(data[0], 15);
    }

    #[test]
    fn top_block_on_sub_chunk_edge_is_inside() {
        let SubChunkHeights::Data(data) = for_sub_chunk(&uniform(80), -64, 0) else {
            panic!("expected data")
        };
        assert!(data.iter().all(|value| *value == 15));
        let SubChunkHeights::Data(data) = for_sub_chunk(&uniform(65), -64, 0) else {
            panic!("expected data")
        };
        assert!(data.iter().all(|value| *value == 0));
        assert_eq!(for_sub_chunk(&uniform(65), -64, 1), SubChunkHeights::TooLow);
    }
}
