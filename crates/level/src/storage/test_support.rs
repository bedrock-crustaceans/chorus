use super::codec::UnresolvedBlocks;
use super::{LevelStorage, StorageResult};
use crate::chunk::Chunk;
use crate::test_util::Lcg;
use bevy_leveldb::WriteBatch;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_vanilla_data::DEFINITIONS;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub(super) struct TempWorld(pub(super) PathBuf);

impl LevelStorage {
    pub(super) fn put(&self, key: Vec<u8>, value: Vec<u8>) {
        let mut batch = WriteBatch::new();
        batch.put(&key, &value);
        self.write(batch);
    }

    pub(super) fn get(&mut self, key: &[u8]) -> StorageResult<Option<Vec<u8>>> {
        self.driver.get(key.to_vec())
    }

    pub(super) fn reported(&mut self) -> UnresolvedBlocks {
        self.driver.collect();
        std::mem::take(&mut self.driver.unresolved)
    }
}

impl TempWorld {
    pub(super) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("chorus-level-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for TempWorld {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

pub(super) fn pool(registry: &BlockRegistry, size: usize) -> Vec<i32> {
    let mut ids: Vec<i32> = registry.get_all_block_ids().into_iter().map(BlockId::raw).collect();
    ids.sort_unstable();
    ids.truncate(size);
    ids
}

pub(super) fn filled_chunk(rng: &mut Lcg, air: i32, blocks: &[i32], biomes: &[i32], x: i32, z: i32) -> Chunk {
    let mut chunk = Chunk::new(x, z, -4, 24, air, 1);
    for _ in 0..3000 {
        let (bx, bz) = (rng.below(16) as u8, rng.below(16) as u8);
        let y = rng.below(384) as i32 - 64;
        let block = blocks[rng.below(blocks.len() as u32) as usize];
        chunk.set_block(bx, y, bz, (rng.below(8) == 0) as usize, block);
    }
    for _ in 0..1500 {
        let y = rng.below(384) as i32 - 64;
        chunk.set_biome(rng.below(16) as u8, y, rng.below(16) as u8, biomes[rng.below(biomes.len() as u32) as usize]);
    }
    chunk
}

pub(super) fn assert_same(loaded: &Chunk, original: &Chunk) {
    assert_eq!((loaded.x, loaded.z), (original.x, original.z));
    assert_eq!(loaded.sub_chunk_count(), original.sub_chunk_count());
    for y in -64..320 {
        for x in 0..16u8 {
            for z in 0..16u8 {
                for layer in 0..2 {
                    assert_eq!(loaded.get_block(x, y, z, layer), original.get_block(x, y, z, layer), "block {x} {y} {z} layer {layer}");
                }
                assert_eq!(loaded.get_biome(x, y, z), original.get_biome(x, y, z), "biome {x} {y} {z}");
            }
        }
    }
}

pub(super) fn settle(storage: &mut LevelStorage) {
    while storage.has_work() {
        storage.drive_requests(Instant::now() + Duration::from_millis(5));
        storage.drive_jobs(Instant::now() + Duration::from_millis(5));
    }
}
