use chorus_block::block_registry::BlockRegistry;
use std::collections::HashSet;
use std::sync::OnceLock;

pub const COLUMNS: usize = 256;

pub type Heights = [i16; COLUMNS];

static NON_BLOCKING: OnceLock<HashSet<i32>> = OnceLock::new();

pub fn install(registry: &BlockRegistry) {
    NON_BLOCKING.get_or_init(|| {
        registry
            .permutations()
            .map(|permutation| permutation.get_hash())
            .filter(|hash| registry.light_dampening(*hash) == 0)
            .collect()
    });
}

pub fn blocks_height(block_id: i32, air_id: i32) -> bool {
    block_id != air_id && !NON_BLOCKING.get().is_some_and(|set| set.contains(&block_id))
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

    fn installed_registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_block::r#impl::DEFINITIONS.iter().copied());
        install(&registry);
        registry
    }

    #[test]
    fn blocks_height_follows_light_dampening() {
        let registry = installed_registry();
        let air = registry.get_block_id("minecraft:air").unwrap();
        let blocks = |identifier: &str| blocks_height(registry.get_block_id(identifier).unwrap(), air);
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
            assert!(!blocks(identifier), "{identifier}");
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
            assert!(blocks(identifier), "{identifier}");
        }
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
