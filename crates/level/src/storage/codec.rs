use super::{StorageError, StorageResult};
use crate::chunk::{BlockEntity, Chunk};
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use crate::sub_chunk::SubChunk;
use crate::tick::PendingTick;
use bevy_leveldb::WriteBatch;
use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::block_upgrade::{UpgradedBlockState, upgrade_block_state};
use chorus_block::hash::HashUtils;
use chorus_block::state::block_state::BlockState;
use chorus_block::tick::TickQueue;
use crossbeam_channel::Sender;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tracing::warn;

const CHUNK_VERSION: u8 = 40;
const SUB_CHUNK_VERSION: u8 = 9;
const FINALIZED: i32 = 2;
const PLAINS: i32 = 1;

const TAG_DATA_3D: u8 = 0x2b;
const TAG_VERSION: u8 = 0x2c;
const TAG_SUB_CHUNK: u8 = 0x2f;
const TAG_BLOCK_ENTITY: u8 = 0x31;
const TAG_PENDING_TICKS: u8 = 0x33;
const TAG_RANDOM_TICKS: u8 = 0x3a;
const TAG_FINALIZED_STATE: u8 = 0x36;

pub(super) fn chunk_keys(dimension: i32, x: i32, z: i32, definition: DimensionDefinition) -> Vec<Vec<u8>> {
    let min = definition.min_sub_chunk_y();
    let mut keys = vec![
        key(dimension, x, z, TAG_VERSION, None),
        key(dimension, x, z, TAG_DATA_3D, None),
        key(dimension, x, z, TAG_BLOCK_ENTITY, None),
        key(dimension, x, z, TAG_PENDING_TICKS, None),
        key(dimension, x, z, TAG_RANDOM_TICKS, None),
    ];
    keys.extend((0..definition.sub_chunk_count()).map(|offset| key(dimension, x, z, TAG_SUB_CHUNK, Some(min.wrapping_add(offset as i8)))));
    keys
}

pub(super) fn chunk_position(dimension: i32, key: &[u8]) -> Option<(i32, i32)> {
    let tag_index = if dimension == 0 { 8 } else { 12 };
    let matches = key.len() == tag_index + 1 && key[tag_index] == TAG_VERSION && (dimension == 0 || key[8..12] == dimension.to_le_bytes());
    matches.then(|| (i32::from_le_bytes([key[0], key[1], key[2], key[3]]), i32::from_le_bytes([key[4], key[5], key[6], key[7]])))
}

pub(super) enum Unresolved {
    Unknown(String, nbtx::Compound),
    StateFallback(String, nbtx::Compound),
}

#[derive(Default)]
pub(super) struct UnresolvedBlocks {
    reported_unknown: HashSet<String>,
    reported_state_fallback: HashSet<String>,
    suppressed: u64,
    last_summary: Option<Instant>,
}

impl UnresolvedBlocks {
    pub(super) fn report(&mut self, report: Unresolved) {
        match report {
            Unresolved::Unknown(name, states) => self.report_unknown(name, &states),
            Unresolved::StateFallback(name, states) => self.report_state_fallback(name, &states),
        }
    }

    fn report_unknown(&mut self, name: String, states: &nbtx::Compound) {
        if !self.reported_unknown.contains(&name) {
            warn!(block = name, states = ?states, "block state is not registered after upgrading; substituting minecraft:unknown");
            self.reported_unknown.insert(name);
        } else {
            self.suppressed = self.suppressed.saturating_add(1);
        }
        self.summarise();
    }

    fn report_state_fallback(&mut self, name: String, states: &nbtx::Compound) {
        if !self.reported_state_fallback.contains(&name) {
            warn!(block = name, states = ?states, "block state is not registered after upgrading; using the block's default permutation");
            self.reported_state_fallback.insert(name);
        } else {
            self.suppressed = self.suppressed.saturating_add(1);
        }
        self.summarise();
    }

    fn summarise(&mut self) {
        let now = Instant::now();
        if self.last_summary.is_none_or(|last| now.duration_since(last) >= Duration::from_secs(60)) {
            if self.suppressed > 0 {
                warn!(
                    count = self.suppressed,
                    distinct_unknown = self.reported_unknown.len(),
                    distinct_state_fallback = self.reported_state_fallback.len(),
                    "additional block states could not be resolved cleanly"
                );
                self.suppressed = 0;
            }
            self.last_summary = Some(now);
        }
    }
}

pub struct ChunkCodec {
    air_id: i32,
    unknown_id: i32,
    permutations: Arc<chorus_block::block_registry::PermutationTable>,
    default_block_ids: HashMap<String, i32>,
    block_nbt: HashMap<i32, OnceLock<Arc<[u8]>>>,
    light_table: crate::light::LightTable,
    unresolved: Sender<Unresolved>,
}

impl ChunkCodec {
    pub(super) fn new(registry: &BlockRegistry, unresolved: Sender<Unresolved>) -> Self {
        let mut default_block_ids = HashMap::new();
        for id in registry.get_all_block_ids() {
            if let Some(permutation) = registry.get_permutation(id) {
                default_block_ids.entry(permutation.get_identifier().to_owned()).or_insert(id.raw());
            }
        }
        Self {
            air_id: registry.air().raw(),
            unknown_id: registry.get_block_id("minecraft:unknown").map_or(-2, BlockId::raw),
            permutations: registry.permutation_table(),
            default_block_ids,
            block_nbt: registry.permutations().map(|permutation| (permutation.get_hash(), OnceLock::new())).collect(),
            light_table: crate::light::LightTable::from_registry(registry),
            unresolved,
        }
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        let Some(nbtx::Value::String(name)) = tag.get("name".as_bytes()) else { return None };
        let states = match tag.get("states".as_bytes()) {
            Some(nbtx::Value::Compound(states)) => states.clone(),
            _ => nbtx::Compound::new(),
        };
        let version = match tag.get("version".as_bytes()) {
            Some(nbtx::Value::Int(version)) => *version,
            _ => 0,
        };
        Some(self.resolve_block(&upgrade_block_state(&name.to_string(), states, version)))
    }

    pub fn encode_chunk(&self, dimension: DimensionType, chunk: &Chunk, live: &[BlockEntity], ticks: &[PendingTick], current_tick: i64) -> StorageResult<WriteBatch> {
        let id = dimension.id();
        let (x, z) = (chunk.x, chunk.z);
        let mut batch = WriteBatch::new();
        batch.put(key(id, x, z, TAG_VERSION, None), [CHUNK_VERSION]);

        for (offset, sub_chunk) in chunk.sub_chunks().iter().enumerate() {
            let index = chunk.min_sub_chunk_y().wrapping_add(offset as i8);
            let sub_key = key(id, x, z, TAG_SUB_CHUNK, Some(index));
            if sub_chunk.is_all_air() && sub_chunk.layers().iter().skip(1).all(|layer| layer.count(self.air_id) == 4096) {
                batch.delete(&sub_key);
            } else {
                batch.put(&sub_key, &self.encode_sub_chunk(sub_chunk, index)?);
            }
        }

        let mut data_3d = Vec::with_capacity(512 + chunk.sub_chunk_count() * 8);
        for height in chunk.heights(&self.light_table).0 {
            data_3d.extend(height.to_le_bytes());
        }
        for sub_chunk in chunk.sub_chunks() {
            sub_chunk.biomes().write_biomes_disk(&mut data_3d);
        }
        batch.put(key(id, x, z, TAG_DATA_3D, None), &data_3d);

        let entities_key = key(id, x, z, TAG_BLOCK_ENTITY, None);
        if chunk.block_entities().is_empty() && live.is_empty() {
            batch.delete(&entities_key);
        } else {
            let mut entities = Vec::new();
            for entity in chunk.block_entities().iter().chain(live) {
                nbtx::to_le_bytes_in(&mut entities, &entity.data)?;
            }
            batch.put(&entities_key, &entities);
        }

        for (tag, queue) in [(TAG_PENDING_TICKS, TickQueue::Scheduled), (TAG_RANDOM_TICKS, TickQueue::Random)] {
            let ticks_key = key(id, x, z, tag, None);
            let queued: Vec<&PendingTick> = ticks.iter().filter(|tick| tick.queue == queue).collect();
            if queued.is_empty() {
                batch.delete(&ticks_key);
            } else {
                batch.put(&ticks_key, &self.encode_pending_ticks(chunk, &queued, current_tick)?);
            }
        }

        batch.put(key(id, x, z, TAG_FINALIZED_STATE, None), FINALIZED.to_le_bytes());
        Ok(batch)
    }

    fn encode_pending_ticks(&self, chunk: &Chunk, ticks: &[&PendingTick], current_tick: i64) -> StorageResult<Vec<u8>> {
        let mut list = Vec::with_capacity(ticks.len());
        for tick in ticks {
            let local = ((tick.pos.x & 15) as u8, tick.pos.y, (tick.pos.z & 15) as u8);
            let liquid = chunk.get_block(local.0, local.1, local.2, 1).filter(|&id| id != self.air_id);
            let id = tick.block.or(liquid).or_else(|| chunk.get_block(local.0, local.1, local.2, 0)).unwrap_or(self.air_id);
            let permutation = self.permutations.get(&id).or_else(|| self.permutations.get(&self.air_id)).expect("air is registered");
            let mut entry = nbtx::Compound::new();
            entry.insert("blockState".into(), permutation.to_nbt());
            entry.insert("time".into(), nbtx::Value::Long(current_tick.saturating_add(tick.delay as i64)));
            entry.insert("x".into(), nbtx::Value::Int(tick.pos.x));
            entry.insert("y".into(), nbtx::Value::Int(tick.pos.y));
            entry.insert("z".into(), nbtx::Value::Int(tick.pos.z));
            list.push(entry);
        }
        let mut root = nbtx::Compound::new();
        root.insert("currentTick".into(), i32::try_from(current_tick).map_or(nbtx::Value::Long(current_tick), nbtx::Value::Int));
        root.insert("tickList".into(), nbtx::Value::List(nbtx::ValueList::Compound(list)));
        let mut bytes = Vec::new();
        nbtx::to_le_bytes_in(&mut bytes, &nbtx::Value::Compound(root))?;
        Ok(bytes)
    }

    fn encode_sub_chunk(&self, sub_chunk: &SubChunk, index: i8) -> StorageResult<Vec<u8>> {
        let layers = sub_chunk.layers();
        let used = if layers.len() > 1 && layers[1..].iter().any(|layer| layer.count(self.air_id) != 4096) {
            layers.len()
        } else {
            1
        };
        let mut buf = vec![SUB_CHUNK_VERSION, used as u8, index as u8];
        let mut failure = None;
        for layer in &layers[..used] {
            layer.write_blocks_disk(&mut buf, |id, buf| match self.block_nbt(id) {
                Ok(nbt) => buf.extend_from_slice(nbt),
                Err(err) => {
                    failure.get_or_insert(err);
                }
            });
        }
        match failure {
            Some(err) => Err(err),
            None => Ok(buf),
        }
    }

    fn block_nbt(&self, id: i32) -> StorageResult<&[u8]> {
        let known = self.permutations.get_key_value(&id).or_else(|| self.permutations.get_key_value(&self.air_id));
        let (cell, permutation) = known
            .and_then(|(id, permutation)| Some((self.block_nbt.get(id)?, permutation)))
            .ok_or(StorageError::Malformed("block without a permutation"))?;
        if let Some(nbt) = cell.get() {
            return Ok(nbt);
        }
        let mut bytes = Vec::new();
        nbtx::to_le_bytes_in(&mut bytes, &permutation.to_nbt())?;
        Ok(cell.get_or_init(|| bytes.into()))
    }

    pub fn decode_chunk(&self, definition: DimensionDefinition, x: i32, z: i32, values: Vec<Option<Vec<u8>>>) -> StorageResult<Option<Chunk>> {
        let mut values = values.into_iter();
        let mut next = || values.next().flatten();
        if next().is_none() {
            return Ok(None);
        }
        let (data_3d, entities, scheduled_ticks, random_ticks) = (next(), next(), next(), next());

        let min = definition.min_sub_chunk_y();
        let count = definition.sub_chunk_count();
        let biomes = match data_3d {
            Some(data) => decode_biomes(&data, count)?,
            None => vec![[PLAINS; 4096]; count],
        };

        let mut ids = HashMap::new();
        let mut sub_chunks = Vec::with_capacity(count);
        for biomes in &biomes {
            let sub_chunk = match next() {
                Some(data) => {
                    let layers = self.decode_sub_chunk(&data, &mut ids)?;
                    let air = [self.air_id; 4096];
                    SubChunk::from_layers(layers.first().unwrap_or(&air), layers.get(1), biomes, self.air_id)
                }
                None => SubChunk::from_layers(&[self.air_id; 4096], None, biomes, self.air_id),
            };
            sub_chunks.push(sub_chunk);
        }

        let mut block_entities = Vec::new();
        if let Some(data) = entities {
            let mut reader = data.as_slice();
            while !reader.is_empty() {
                let data: nbtx::Value = nbtx::from_le_bytes(&mut reader)?;
                let y = match &data {
                    nbtx::Value::Compound(tag) => match tag.get("y".as_bytes()) {
                        Some(nbtx::Value::Int(y)) => *y,
                        _ => continue,
                    },
                    _ => continue,
                };
                block_entities.push(BlockEntity { y, data });
            }
        }

        let mut pending_ticks = Vec::new();
        for (data, queue) in [(scheduled_ticks, TickQueue::Scheduled), (random_ticks, TickQueue::Random)] {
            if let Some(data) = data {
                pending_ticks.extend(decode_pending_ticks(&data, queue, |tag| self.resolve_block_tag(tag)));
            }
        }

        let mut chunk = Chunk::from_sub_chunks(x, z, min, sub_chunks, block_entities);
        chunk.set_pending_ticks(pending_ticks);
        Ok(Some(chunk))
    }

    fn decode_sub_chunk(&self, data: &[u8], ids: &mut HashMap<Vec<u8>, i32>) -> StorageResult<Vec<[i32; 4096]>> {
        let mut reader = data;
        let version = read_u8(&mut reader)?;
        let layer_count = match version {
            8 => read_u8(&mut reader)?,
            9 => {
                let count = read_u8(&mut reader)?;
                read_u8(&mut reader)?;
                count
            }
            _ => return Err(StorageError::Malformed("sub chunk version")),
        };

        let mut layers = Vec::with_capacity(layer_count as usize);
        for _ in 0..layer_count {
            let bits = (read_u8(&mut reader)? >> 1) as usize;
            let indices = read_indices(&mut reader, bits)?;
            let palette_len = read_u32(&mut reader)? as usize;
            let mut palette = Vec::with_capacity(palette_len);
            for _ in 0..palette_len {
                palette.push(self.read_block(&mut reader, ids)?);
            }
            let mut blocks = [self.air_id; 4096];
            for (block, index) in blocks.iter_mut().zip(indices) {
                *block = *palette.get(index as usize).ok_or(StorageError::Malformed("sub chunk palette index"))?;
            }
            layers.push(blocks);
        }
        Ok(layers)
    }

    fn read_block(&self, reader: &mut &[u8], ids: &mut HashMap<Vec<u8>, i32>) -> StorageResult<i32> {
        let start = *reader;
        let tag: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(reader)?;
        let raw = &start[..start.len() - reader.len()];
        if let Some(&id) = ids.get(raw) {
            return Ok(id);
        }

        let Some(nbtx::Value::String(name)) = tag.get("name") else {
            return Err(StorageError::Malformed("block name"));
        };
        let states = match tag.get("states") {
            Some(nbtx::Value::Compound(states)) => states.clone(),
            _ => nbtx::Compound::new(),
        };
        let version = match tag.get("version") {
            Some(nbtx::Value::Int(version)) => *version,
            _ => 0,
        };

        let upgraded = upgrade_block_state(&name.to_string(), states, version);
        let id = self.resolve_block(&upgraded);
        ids.insert(raw.to_vec(), id);
        Ok(id)
    }

    fn resolve_block(&self, upgraded: &UpgradedBlockState) -> i32 {
        let exact = HashUtils::hash_block_nbt(&upgraded.name, upgraded.states.clone());
        if self.permutations.contains_key(&exact) {
            return exact;
        }

        if let Some(&default_id) = self.default_block_ids.get(&upgraded.name) {
            if let Some(id) = self.resolve_from_default(default_id, &upgraded.name, &upgraded.states) {
                return id;
            }
            let _ = self.unresolved.send(Unresolved::StateFallback(upgraded.name.clone(), upgraded.states.clone()));
            return default_id;
        }

        let _ = self.unresolved.send(Unresolved::Unknown(upgraded.name.clone(), upgraded.states.clone()));
        self.unknown_id
    }

    fn resolve_from_default(&self, default_id: i32, name: &str, states: &nbtx::Compound) -> Option<i32> {
        let default = self.permutations.get(&default_id)?;
        let mut resolved = default.get_states().clone();

        for (key, value) in states {
            let state_name = key.to_string();
            let Some((definition_key, definition_value)) = resolved.iter().find(|(key, _)| key.as_ref() == state_name.as_str()).map(|(key, value)| (key.clone(), value.clone())) else {
                continue;
            };

            let value = match (&definition_value, value) {
                (BlockState::Bool(_), nbtx::Value::Byte(value)) => Some(BlockState::Bool(*value != 0)),
                (BlockState::Bool(_), nbtx::Value::Int(value)) => Some(BlockState::Bool(*value != 0)),
                (BlockState::Int(_), nbtx::Value::Int(value)) => Some(BlockState::Int(*value)),
                (BlockState::Int(_), nbtx::Value::Byte(value)) => Some(BlockState::Int(i32::from(*value))),
                (BlockState::Enum(_), nbtx::Value::String(value)) => Some(BlockState::from(value.to_string())),
                _ => None,
            };

            if let Some(value) = value {
                resolved.insert(definition_key, value);
            }
        }

        let candidate = HashUtils::hash_block_permutation(name, &resolved);
        self.permutations.contains_key(&candidate).then_some(candidate)
    }
}

fn decode_pending_ticks(data: &[u8], queue: TickQueue, resolve: impl Fn(&nbtx::Compound) -> Option<i32>) -> Vec<PendingTick> {
    let mut reader = data;
    let Ok(nbtx::Value::Compound(root)) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader) else {
        return Vec::new();
    };
    let current = match root.get("currentTick".as_bytes()) {
        Some(nbtx::Value::Int(tick)) => i64::from(*tick),
        Some(nbtx::Value::Long(tick)) => *tick,
        _ => 0,
    };
    let Some(nbtx::Value::List(nbtx::ValueList::Compound(ticks))) = root.get("tickList".as_bytes()) else {
        return Vec::new();
    };
    let int = |tick: &nbtx::Compound, name: &str| match tick.get(name.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    };
    ticks
        .iter()
        .filter_map(|tick| {
            let Some(nbtx::Value::Long(time)) = tick.get("time".as_bytes()) else { return None };
            Some(PendingTick {
                pos: glam::IVec3::new(int(tick, "x")?, int(tick, "y")?, int(tick, "z")?),
                delay: time.saturating_sub(current).max(0) as u64,
                block: match tick.get("blockState".as_bytes()) {
                    Some(nbtx::Value::Compound(state)) => resolve(state),
                    _ => None,
                },
                queue,
            })
        })
        .collect()
}

pub(super) fn decode_entities(values: Vec<Option<Vec<u8>>>) -> StorageResult<Vec<nbtx::Value>> {
    let mut entities = Vec::with_capacity(values.len());
    for data in values.into_iter().flatten() {
        entities.push(nbtx::from_le_bytes(&mut data.as_slice())?);
    }
    Ok(entities)
}

pub(super) fn decode_stored_actors(ids: &[i64], values: Vec<Option<Vec<u8>>>) -> Vec<(i64, Option<nbtx::Value>)> {
    ids.iter().zip(values).filter_map(|(&id, data)| Some((id, nbtx::from_le_bytes(&mut data?.as_slice()).ok()))).collect()
}

pub(super) fn digp_key(dimension: i32, x: i32, z: i32) -> Vec<u8> {
    let mut key = b"digp".to_vec();
    key.extend(x.to_le_bytes());
    key.extend(z.to_le_bytes());
    if dimension != 0 {
        key.extend(dimension.to_le_bytes());
    }
    key
}

pub(super) fn actor_key(id: &[u8]) -> Vec<u8> {
    let mut key = b"actorprefix".to_vec();
    key.extend_from_slice(id);
    key
}

pub(super) fn player_key(uuid: &str) -> Vec<u8> {
    format!("player_server_{uuid}").into_bytes()
}

pub(super) fn corrupt_player_key(uuid: &str) -> Vec<u8> {
    format!("player_server_{uuid}.corrupt").into_bytes()
}

fn key(dimension: i32, x: i32, z: i32, tag: u8, index: Option<i8>) -> Vec<u8> {
    let mut key = Vec::with_capacity(14);
    key.extend(x.to_le_bytes());
    key.extend(z.to_le_bytes());
    if dimension != 0 {
        key.extend(dimension.to_le_bytes());
    }
    key.push(tag);
    if let Some(index) = index {
        key.push(index as u8);
    }
    key
}

fn read_u8(reader: &mut &[u8]) -> StorageResult<u8> {
    let mut byte = [0; 1];
    reader.read_exact(&mut byte)?;
    Ok(byte[0])
}

fn read_u32(reader: &mut &[u8]) -> StorageResult<u32> {
    let mut bytes = [0; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_indices(reader: &mut &[u8], bits: usize) -> StorageResult<[u16; 4096]> {
    let mut indices = [0u16; 4096];
    if bits == 0 {
        return Ok(indices);
    }
    if bits > 16 {
        return Err(StorageError::Malformed("bits per block"));
    }
    let per_word = 32 / bits;
    let mask = (1u32 << bits) - 1;
    for word in 0..4096usize.div_ceil(per_word) {
        let packed = read_u32(reader)?;
        for slot in 0..per_word {
            let index = word * per_word + slot;
            if index < 4096 {
                indices[index] = ((packed >> (slot * bits)) & mask) as u16;
            }
        }
    }
    Ok(indices)
}

fn decode_biomes(data: &[u8], count: usize) -> StorageResult<Vec<[i32; 4096]>> {
    let mut reader = data.get(512..).ok_or(StorageError::Malformed("biome heightmap"))?;
    let mut sections: Vec<[i32; 4096]> = Vec::with_capacity(count);
    while sections.len() < count && !reader.is_empty() {
        let bits = (read_u8(&mut reader)? >> 1) as usize;
        if bits == 0x7f {
            sections.push(sections.last().copied().unwrap_or([PLAINS; 4096]));
            continue;
        }
        if bits == 0 {
            sections.push([read_u32(&mut reader)? as i32; 4096]);
            continue;
        }
        let indices = read_indices(&mut reader, bits)?;
        let palette = (0..read_u32(&mut reader)?).map(|_| read_u32(&mut reader).map(|id| id as i32)).collect::<StorageResult<Vec<_>>>()?;
        let mut biomes = [PLAINS; 4096];
        for (biome, index) in biomes.iter_mut().zip(indices) {
            *biome = *palette.get(index as usize).ok_or(StorageError::Malformed("biome palette index"))?;
        }
        sections.push(biomes);
    }
    while sections.len() < count {
        sections.push(sections.last().copied().unwrap_or([PLAINS; 4096]));
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::LevelStorage;
    use crate::storage::test_support::*;
    use crate::test_util::Lcg;
    use glam::IVec3;

    #[test]
    fn a_custom_height_chunk_loads_with_its_definition() {
        let world = TempWorld::new("custom-height");
        let registry = registry();
        let air = registry.air();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let definition = DimensionDefinition::new(-32, 160);
        let mut chunk = Chunk::new(0, 0, definition.min_sub_chunk_y(), definition.sub_chunk_count(), air.raw(), 1);
        chunk.set_block(3, -20, 4, 0, stone.raw());
        chunk.set_block(5, 100, 6, 0, stone.raw());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();
        let loaded = storage.load_chunk(DimensionType::Overworld, definition, 0, 0).unwrap().expect("chunk was saved");
        assert_eq!((loaded.min_sub_chunk_y(), loaded.sub_chunk_count()), (-2, 10));
        assert_eq!(loaded.get_block(3, -20, 4, 0), Some(stone.raw()));
        assert_eq!(loaded.get_block(5, 100, 6, 0), Some(stone.raw()));
    }

    #[test]
    fn chunks_survive_a_save_and_load_through_the_database() {
        let world = TempWorld::new("round-trip");
        let registry = registry();
        let air = registry.air();
        let blocks = pool(&registry, 40);
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let mut rng = Lcg::new(99);

        let originals: Vec<Chunk> = (0..3).map(|i| filled_chunk(&mut rng, air.raw(), &blocks, &[1, 2, 7, 39], i, -i)).collect();
        for chunk in &originals {
            storage.save_chunk(DimensionType::Overworld, chunk, 0).unwrap();
        }
        storage.flush_blocking().unwrap();

        for original in &originals {
            let loaded = storage
                .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), original.x, original.z)
                .unwrap()
                .expect("chunk was saved");
            assert_same(&loaded, original);
            assert!(!loaded.is_dirty());
        }
    }

    #[test]
    fn pending_fluid_ticks_survive_a_save_and_load_in_the_vanilla_format() {
        let world = TempWorld::new("pending-ticks");
        let registry = registry();
        let air = registry.air();
        let water = registry.get_block_id("minecraft:water").unwrap();
        let lava = registry.get_block_id("minecraft:lava").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let mut chunk = Chunk::new(2, -3, -4, 24, air.raw(), 1);
        let (water_at, lava_at) = (IVec3::new(35, 20, -40), IVec3::new(37, -50, -41));
        chunk.set_block(3, 20, 8, 0, water.raw());
        chunk.set_block(5, -50, 7, 0, lava.raw());
        chunk.set_pending_ticks(vec![
            PendingTick {
                pos: water_at,
                delay: 5,
                block: None,
                queue: TickQueue::Scheduled,
            },
            PendingTick {
                pos: lava_at,
                delay: 30,
                block: None,
                queue: TickQueue::Scheduled,
            },
        ]);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let raw = storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().expect("the ticks are stored under the vanilla key");
        let mut reader = raw.as_slice();
        let nbtx::Value::Compound(root) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader).unwrap() else {
            panic!("a compound")
        };
        assert!(matches!(root.get("currentTick".as_bytes()), Some(nbtx::Value::Int(_))));
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(list))) = root.get("tickList".as_bytes()) else {
            panic!("a tick list")
        };
        assert_eq!(list.len(), 2);
        let Some(nbtx::Value::Compound(state)) = list[0].get("blockState".as_bytes()) else {
            panic!("a block state")
        };
        assert!(matches!(state.get("name".as_bytes()), Some(nbtx::Value::String(name)) if name.as_slice() == b"minecraft:water"));

        let mut loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3)
            .unwrap()
            .expect("chunk was saved");
        let mut ticks = loaded.take_pending_ticks();
        ticks.sort_by_key(|tick| tick.delay);
        assert_eq!(ticks.len(), 2);
        assert_eq!((ticks[0].pos, ticks[0].delay), (water_at, 5));
        assert_eq!((ticks[1].pos, ticks[1].delay), (lava_at, 30));
        assert_eq!((ticks[0].block, ticks[1].block), (Some(water.raw()), Some(lava.raw())));

        chunk.set_pending_ticks(Vec::new());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();
        assert!(storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().is_none());
    }

    #[test]
    fn liquid_on_the_second_layer_and_its_pending_tick_survive_a_save_and_load() {
        let world = TempWorld::new("layer-one-liquid");
        let registry = registry();
        let air = registry.air();
        let water = registry.get_block_id("minecraft:water").unwrap();
        let carpet = registry.get_block_id("minecraft:blue_carpet").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let mut chunk = Chunk::new(2, -3, -4, 24, air.raw(), 1);
        let at = IVec3::new(35, 20, -40);
        chunk.set_block(3, 20, 8, 0, carpet.raw());
        chunk.set_block(3, 20, 8, 1, water.raw());
        chunk.set_pending_ticks(vec![PendingTick {
            pos: at,
            delay: 5,
            block: None,
            queue: TickQueue::Scheduled,
        }]);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let raw = storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().expect("the ticks are stored");
        let mut reader = raw.as_slice();
        let nbtx::Value::Compound(root) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader).unwrap() else {
            panic!("a compound")
        };
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(list))) = root.get("tickList".as_bytes()) else {
            panic!("a tick list")
        };
        let Some(nbtx::Value::Compound(state)) = list[0].get("blockState".as_bytes()) else {
            panic!("a block state")
        };
        assert!(matches!(state.get("name".as_bytes()), Some(nbtx::Value::String(name)) if name.as_slice() == b"minecraft:water"));

        let mut loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3)
            .unwrap()
            .expect("chunk was saved");
        assert_eq!(loaded.get_block(3, 20, 8, 0), Some(carpet.raw()));
        assert_eq!(loaded.get_block(3, 20, 8, 1), Some(water.raw()));
        assert_eq!(loaded.take_pending_ticks().len(), 1);
    }

    #[test]
    fn saved_chunks_are_still_there_after_reopening_the_database() {
        let world = TempWorld::new("reopen");
        let registry = registry();
        let air = registry.air();
        let blocks = pool(&registry, 12);
        let mut rng = Lcg::new(5);
        let original = filled_chunk(&mut rng, air.raw(), &blocks, &[1, 4], 7, 8);

        {
            let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
            storage.save_chunk(DimensionType::Overworld, &original, 0).unwrap();
            storage.flush_blocking().unwrap();
        }

        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 7, 8)
            .unwrap()
            .expect("chunk was saved");
        assert_same(&loaded, &original);
    }

    #[test]
    fn saved_heightmaps_are_computed_from_the_blocks() {
        let world = TempWorld::new("heights");
        let registry = registry();
        let air = registry.air();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut original = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        original.set_block(3, 40, 9, 0, stone.raw());
        storage.save_chunk(DimensionType::Overworld, &original, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        let table = crate::light::LightTable::from_registry(&registry);
        assert_eq!(crate::heightmap::compute(&loaded, &table)[9 * 16 + 3], 105);
    }

    #[test]
    fn an_empty_chunk_round_trips_as_air() {
        let world = TempWorld::new("empty");
        let registry = registry();
        let air = registry.air();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let original = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        storage.save_chunk(DimensionType::Overworld, &original, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        assert_same(&loaded, &original);
        assert_eq!(loaded.highest_non_air_sub_chunk_y_relative(), -4);
    }

    fn block_entity(x: i32, y: i32, z: i32, marker: i32) -> nbtx::Value {
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String("Chest".into()));
        tag.insert("x".into(), nbtx::Value::Int(x));
        tag.insert("y".into(), nbtx::Value::Int(y));
        tag.insert("z".into(), nbtx::Value::Int(z));
        tag.insert("marker".into(), nbtx::Value::Int(marker));
        nbtx::Value::Compound(tag)
    }

    #[test]
    fn block_entities_survive_a_save_and_load_and_can_be_removed() {
        let world = TempWorld::new("block-entities");
        let registry = registry();
        let air = registry.air();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(2, -1, -4, 24, air.raw(), 1);
        chunk.set_block_entity(33, 70, -9, block_entity(33, 70, -9, 1));
        chunk.set_block_entity(34, -20, -10, block_entity(34, -20, -10, 2));
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let mut loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -1).unwrap().unwrap();
        assert_eq!(loaded.block_entity_at(33, 70, -9), Some(&block_entity(33, 70, -9, 1)));
        assert_eq!(loaded.block_entity_at(34, -20, -10), Some(&block_entity(34, -20, -10, 2)));
        assert_eq!(loaded.block_entity_at(33, 71, -9), None);

        loaded.remove_block_entity(33, 70, -9);
        storage.save_chunk(DimensionType::Overworld, &loaded, 0).unwrap();
        storage.flush_blocking().unwrap();

        let reloaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -1).unwrap().unwrap();
        assert_eq!(reloaded.block_entity_at(33, 70, -9), None);
        assert_eq!(reloaded.block_entities().len(), 1);
    }

    #[test]
    fn a_chunk_that_was_never_saved_loads_as_none() {
        let world = TempWorld::new("missing");
        let mut storage = LevelStorage::open(&world.0, &registry(), 4).unwrap();
        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 12, 12).unwrap().is_none());
    }

    #[test]
    fn dimensions_keep_their_chunks_apart() {
        let world = TempWorld::new("dimensions");
        let registry = registry();
        let air = registry.air().raw();
        let stone = registry.get_block_id("minecraft:stone").unwrap().raw();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut blocks = [air; 4096];
        blocks[SubChunk::index(1, 2, 3)] = stone;
        let mut sub_chunks: Vec<SubChunk> = (0..8).map(|_| SubChunk::new(air, 8)).collect();
        sub_chunks[0] = SubChunk::from_layers(&blocks, None, &[8; 4096], air);
        let nether = Chunk::from_sub_chunks(0, 0, 0, sub_chunks, Vec::new());
        storage.save_chunk(DimensionType::Nether, &nether, 0).unwrap();
        storage.flush_blocking().unwrap();

        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().is_none());
        let loaded = storage.load_chunk(DimensionType::Nether, DimensionType::Nether.definition(), 0, 0).unwrap().unwrap();
        assert_eq!(loaded.sub_chunk_count(), 8);
        assert_eq!(loaded.get_block(1, 2, 3, 0), Some(stone));
        assert_eq!(loaded.get_biome(0, 0, 0), Some(8));
    }

    #[test]
    fn a_single_block_placed_in_an_empty_chunk_is_saved() {
        let world = TempWorld::new("single-block");
        let registry = registry();
        let air = registry.air();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        chunk.set_block(1, 100, 3, 0, stone.raw());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        assert_eq!(loaded.get_block(1, 100, 3, 0), Some(stone.raw()));
    }

    #[test]
    fn a_sub_chunk_emptied_after_a_save_is_removed_on_the_next_save() {
        let world = TempWorld::new("emptied");
        let registry = registry();
        let air = registry.air();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        chunk.set_block(0, 100, 0, 0, stone.raw());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        chunk.set_block(0, 100, 0, 0, air.raw());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        storage.flush_blocking().unwrap();

        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        assert_eq!(loaded.get_block(0, 100, 0, 0), Some(air.raw()));
        assert_eq!(loaded.highest_non_air_sub_chunk_y_relative(), -4);
    }

    #[test]
    fn ticks_round_trip_by_position_with_the_block_as_state_and_the_remaining_delay() {
        let world = TempWorld::new("pending-block-ticks");
        let registry = registry();
        let air = registry.air();
        let sand = registry.get_block_id("minecraft:sand").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(2, -3, -4, 24, air.raw(), 1);
        chunk.set_block(1, 70, 8, 0, sand.raw());
        let ticks = vec![
            PendingTick {
                pos: IVec3::new(33, 70, -40),
                delay: 30,
                block: Some(sand.raw()),
                queue: TickQueue::Scheduled,
            },
            PendingTick {
                pos: IVec3::new(34, 5, -41),
                delay: 0,
                block: Some(air.raw()),
                queue: TickQueue::Scheduled,
            },
            PendingTick {
                pos: IVec3::new(35, 70, -40),
                delay: 161,
                block: Some(sand.raw()),
                queue: TickQueue::Random,
            },
        ];
        chunk.set_pending_ticks(ticks.clone());
        storage.save_chunk(DimensionType::Overworld, &chunk, 100).unwrap();
        storage.flush_blocking().unwrap();

        let raw = storage.get(&key(0, 2, -3, TAG_PENDING_TICKS, None)).unwrap().expect("the vanilla key holds the ticks");
        let mut reader = raw.as_slice();
        let nbtx::Value::Compound(root) = nbtx::from_le_bytes::<nbtx::Value>(&mut reader).unwrap() else {
            panic!("a compound")
        };
        assert!(matches!(root.get("currentTick".as_bytes()), Some(nbtx::Value::Int(100))));
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(list))) = root.get("tickList".as_bytes()) else {
            panic!("a tick list")
        };
        assert_eq!(list.len(), 2);
        assert!(storage.get(&key(0, 2, -3, TAG_RANDOM_TICKS, None)).unwrap().is_some(), "random queue ticks have their own vanilla key");
        assert!(matches!(list[0].get("time".as_bytes()), Some(nbtx::Value::Long(130))));
        let Some(nbtx::Value::Compound(state)) = list[0].get("blockState".as_bytes()) else {
            panic!("a block state")
        };
        assert!(matches!(state.get("name".as_bytes()), Some(nbtx::Value::String(name)) if name.as_slice() == b"minecraft:sand"));

        let mut loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3).unwrap().unwrap();
        let mut loaded_ticks = loaded.take_pending_ticks();
        loaded_ticks.sort_by_key(|tick| tick.pos.x);
        assert_eq!(loaded_ticks, ticks);

        chunk.set_pending_ticks(Vec::new());
        storage.save_chunk(DimensionType::Overworld, &chunk, 100).unwrap();
        let cleared = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, -3).unwrap().unwrap();
        assert!(cleared.pending_ticks().is_empty());
        assert!(storage.get(&key(0, 2, -3, TAG_RANDOM_TICKS, None)).unwrap().is_none());
    }

    #[test]
    fn bad_pending_ticks_never_cost_the_chunk() {
        let world = TempWorld::new("bad-pending-ticks");
        let registry = registry();
        let air = registry.air();
        let sand = registry.get_block_id("minecraft:sand").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut chunk = Chunk::new(0, 0, -4, 24, air.raw(), 1);
        chunk.set_block(1, 10, 1, 0, sand.raw());
        chunk.set_pending_ticks(vec![PendingTick {
            pos: IVec3::new(1, 10, 1),
            delay: 5,
            block: Some(sand.raw()),
            queue: TickQueue::Scheduled,
        }]);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        assert_eq!(loaded.pending_ticks().len(), 1);

        storage.put(key(0, 0, 0, TAG_PENDING_TICKS, None), vec![1, 2, 3]);
        let loaded = storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0).unwrap().unwrap();
        assert!(loaded.pending_ticks().is_empty());
        assert_eq!(loaded.get_block(1, 10, 1, 0), Some(sand.raw()));
    }

    #[test]
    fn read_indices_unpacks_each_width() {
        for bits in [1usize, 2, 3, 4, 5, 6, 8, 16] {
            let per_word = 32 / bits;
            let mut rng = Lcg::new(bits as u64);
            let expected: Vec<u16> = (0..4096).map(|_| rng.below(1 << bits) as u16).collect();
            let mut bytes = Vec::new();
            for chunk in expected.chunks(per_word) {
                let mut word = 0u32;
                for (slot, &value) in chunk.iter().enumerate() {
                    word |= (value as u32) << (slot * bits);
                }
                bytes.extend(word.to_le_bytes());
            }

            let mut reader = bytes.as_slice();
            let indices = read_indices(&mut reader, bits).unwrap();
            assert_eq!(indices.as_slice(), expected.as_slice(), "bits {bits}");
            assert!(reader.is_empty());
        }
    }

    #[test]
    fn read_indices_rejects_impossible_widths_and_short_data() {
        assert!(read_indices(&mut [].as_slice(), 17).is_err());
        assert!(read_indices(&mut [0u8; 8].as_slice(), 4).is_err());
        assert_eq!(read_indices(&mut [].as_slice(), 0).unwrap(), [0u16; 4096]);
    }

    #[test]
    fn decode_biomes_handles_uniform_and_repeated_sections() {
        let mut data = vec![0u8; 512];
        data.push(0);
        data.extend(9u32.to_le_bytes());
        data.push(0x7f << 1);
        let sections = decode_biomes(&data, 2).unwrap();
        assert_eq!(sections[0], [9; 4096]);
        assert_eq!(sections[1], [9; 4096]);
        assert!(decode_biomes(&[0u8; 10], 1).is_err());
    }

    fn palette_nbt(name: &str, version: i32, states: &[(&str, nbtx::Value)]) -> Vec<u8> {
        let mut state_tag = nbtx::Compound::new();
        for (key, value) in states {
            state_tag.insert((*key).into(), value.clone());
        }

        let mut tag = nbtx::Compound::new();
        tag.insert("name".into(), nbtx::Value::String(name.into()));
        tag.insert("states".into(), nbtx::Value::Compound(state_tag));
        tag.insert("version".into(), nbtx::Value::Int(version));
        nbtx::to_le_bytes(&nbtx::Value::Compound(tag)).unwrap()
    }

    fn read_palette_block(storage: &LevelStorage, name: &str, version: i32, states: &[(&str, nbtx::Value)]) -> i32 {
        let bytes = palette_nbt(name, version, states);
        let mut reader = bytes.as_slice();
        storage.codec.read_block(&mut reader, &mut HashMap::new()).unwrap()
    }

    #[test]
    fn legacy_palette_entries_are_upgraded_before_lookup() {
        let world = TempWorld::new("upgrade-rename");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:tripWire", 0x0112_0A01, &[]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:trip_wire").map(BlockId::raw));
        assert!(registry.get_permutation(BlockId(id)).is_some());
    }

    #[test]
    fn flattened_palette_entries_resolve_to_the_modern_block() {
        let world = TempWorld::new("upgrade-flatten");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:wool", 0x0113_3C00, &[("color", nbtx::Value::String("silver".into()))]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:light_gray_wool").map(BlockId::raw));
    }

    #[test]
    fn upgraded_state_additions_resolve_to_a_registered_permutation() {
        let world = TempWorld::new("upgrade-state-add");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(
            &storage,
            "minecraft:oak_stairs",
            0x0115_1E00,
            &[("upside_down_bit", nbtx::Value::Byte(0)), ("weirdo_direction", nbtx::Value::Int(1))],
        );
        let expected = registry
            .get_block_id_with_states(
                "minecraft:oak_stairs",
                &[("upside_down_bit", false.into()), ("weirdo_direction", 1.into()), ("minecraft:corner", "none".into())],
            )
            .unwrap();
        assert_eq!(id, expected.raw());
    }

    #[test]
    fn unknown_blocks_fall_back_to_the_unknown_block() {
        let world = TempWorld::new("upgrade-unknown");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let unknown = registry.get_block_id("minecraft:unknown").unwrap();

        let id = read_palette_block(&storage, "minecraft:not_a_block", 0x0112_0A01, &[("mystery", nbtx::Value::Int(3))]);
        assert_eq!(id, unknown.raw());
        assert_eq!(registry.get_permutation(BlockId(id)).unwrap().get_identifier(), "minecraft:unknown");
        assert!(storage.reported().reported_unknown.contains("minecraft:not_a_block"));
    }

    #[test]
    fn upgraded_but_unregistered_blocks_fall_back_to_unknown_instead_of_air() {
        let world = TempWorld::new("upgrade-unregistered");
        let registry = registry();
        let air = registry.air();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:concretePowder", 0x0112_0A01, &[]);
        assert_ne!(id, air.raw());
        assert_eq!(id, registry.get_block_id("minecraft:unknown").unwrap().raw());
    }

    #[test]
    fn renamed_then_flattened_blocks_resolve_to_the_coloured_block() {
        let world = TempWorld::new("upgrade-rename-flatten");
        let registry = registry();
        let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(&storage, "minecraft:concretePowder", 0x0112_0A01, &[("color", nbtx::Value::String("white".into()))]);
        assert_eq!(Some(id), registry.get_block_id("minecraft:white_concrete_powder").map(BlockId::raw));
    }

    #[test]
    fn unresolvable_states_fall_back_to_the_default_permutation() {
        let world = TempWorld::new("upgrade-state-fallback");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let id = read_palette_block(
            &storage,
            "minecraft:oak_stairs",
            chorus_core::info::BLOCK_STATE_VERSION,
            &[("upside_down_bit", nbtx::Value::Byte(0)), ("weirdo_direction", nbtx::Value::Int(99))],
        );
        assert_eq!(Some(id), registry.get_block_id("minecraft:oak_stairs").map(BlockId::raw));
        assert!(storage.reported().reported_state_fallback.contains("minecraft:oak_stairs"));
    }

    #[test]
    fn loading_a_chunk_upgrades_legacy_palette_entries() {
        let world = TempWorld::new("upgrade-chunk-load");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();

        let mut sub_chunk = vec![SUB_CHUNK_VERSION, 1, 0, 0];
        sub_chunk.extend(1u32.to_le_bytes());
        sub_chunk.extend(palette_nbt("minecraft:tripWire", 0x0112_0A01, &[]));

        storage.put(key(DimensionType::Overworld.id(), 0, 0, TAG_VERSION, None), vec![CHUNK_VERSION]);
        storage.put(key(DimensionType::Overworld.id(), 0, 0, TAG_SUB_CHUNK, Some(0)), sub_chunk);

        let chunk = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0)
            .unwrap()
            .expect("chunk was written");
        assert_eq!(chunk.get_block(0, 0, 0, 0), registry.get_block_id("minecraft:trip_wire").map(BlockId::raw));
    }
}
