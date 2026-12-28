use crate::chunk::{BlockEntity, Chunk};
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use crate::player_data::PlayerData;
use crate::tick::PendingTick;
use bevy_leveldb::compressor::{RawDeflateCompressor, ZlibCompressor};
use bevy_leveldb::{Drive, LevelDb, MemFiles, Options, Property, WriteBatch};
use bevy_tasks::AsyncComputeTaskPool;
use chorus_block::block_registry::BlockRegistry;
use crossbeam_channel::{Sender, unbounded};
use driver::{Driver, Request};
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use tracing::warn;

mod codec;
mod driver;
mod level_data;
#[cfg(test)]
mod test_support;

pub use codec::ChunkCodec;
use codec::{actor_key, chunk_keys, corrupt_player_key, digp_key, player_key};
pub use level_data::{LevelData, UNSET_SPAWN_Y, WorldGenerator};

#[derive(Debug)]
pub enum StorageError {
    Database(String),
    Io(std::io::Error),
    Nbt(nbtx::Error),
    Malformed(&'static str),
}

impl Display for StorageError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(message) => write!(f, "database error: {message}"),
            Self::Io(error) => write!(f, "io error: {error}"),
            Self::Nbt(error) => write!(f, "nbt error: {error}"),
            Self::Malformed(what) => write!(f, "malformed {what}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<nbtx::Error> for StorageError {
    fn from(error: nbtx::Error) -> Self {
        Self::Nbt(error)
    }
}

fn database_error(error: impl Display) -> StorageError {
    StorageError::Database(error.to_string())
}

pub type StorageResult<T> = Result<T, StorageError>;

const BLOCK_SIZE: usize = 32 * 1024;
const MAX_PARALLEL_PARTS: usize = 4;
const BLOOM_BITS_PER_KEY: u32 = 10;

pub struct StorageRequestsTask;

pub struct StorageJobsTask;

pub type LoadResult = (i32, i32, StorageResult<Option<Chunk>>);
pub type PlayerRead = StorageResult<Option<Vec<u8>>>;
pub type EntitiesResult = (DimensionType, i32, i32, StorageResult<StoredActors>);

#[derive(Debug, Default)]
pub struct StoredActors {
    pub actors: Vec<(i64, Option<nbtx::Value>)>,
}

#[derive(Debug, Default)]
pub struct ActorBatch {
    actors: HashMap<i64, Option<Vec<u8>>>,
    chunks: Vec<(Vec<u8>, Vec<u8>)>,
}

impl ActorBatch {
    pub fn put_actor(&mut self, id: i64, nbt: &nbtx::Value) -> StorageResult<()> {
        self.actors.insert(id, Some(nbtx::to_le_bytes(nbt)?));
        Ok(())
    }

    pub fn delete_actor(&mut self, id: i64) {
        self.actors.entry(id).or_insert(None);
    }

    pub fn put_chunk(&mut self, dimension: DimensionType, x: i32, z: i32, ids: &[i64]) {
        let ids = ids.iter().flat_map(|id| id.to_le_bytes()).collect();
        self.chunks.push((digp_key(dimension.id(), x, z), ids));
    }

    fn into_writes(self) -> WriteBatch {
        let mut batch = WriteBatch::new();
        for (id, nbt) in self.actors {
            let key = actor_key(&id.to_le_bytes());
            match nbt {
                Some(nbt) => batch.put(key, &nbt),
                None => batch.delete(key),
            };
        }
        for (key, ids) in self.chunks {
            if ids.is_empty() {
                batch.delete(&key);
            } else {
                batch.put(&key, &ids);
            }
        }
        batch
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldState {
    Released,
    Saving,
    Ready,
    Failed,
}

fn parallel_parts() -> usize {
    AsyncComputeTaskPool::try_get().map_or(1, |pool| pool.thread_num().clamp(1, MAX_PARALLEL_PARTS))
}

fn options(compression_level: u8) -> Options {
    Options::default()
        .block_size(BLOCK_SIZE)
        .bloom_filter(BLOOM_BITS_PER_KEY)
        .flush_parts(parallel_parts())
        .compaction_parts(parallel_parts())
        .register_compressor(ZlibCompressor::new(compression_level))
        .compressor(RawDeflateCompressor::new(compression_level))
}

pub struct StorageHandle {
    path: PathBuf,
    in_memory: bool,
    codec: Arc<ChunkCodec>,
    requests: Sender<Request>,
    queued_writes: Arc<AtomicUsize>,
}

impl StorageHandle {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn resolve_block_tag(&self, tag: &nbtx::Compound) -> Option<i32> {
        self.codec.resolve_block_tag(tag)
    }

    pub fn request_chunk(&self, dimension: DimensionType, definition: DimensionDefinition, x: i32, z: i32, reply: Sender<LoadResult>) {
        let _ = self.requests.send(Request::Load { dimension, definition, x, z, reply });
    }

    pub fn request_player(&self, uuid: &str, reply: Sender<PlayerRead>) {
        let _ = self.requests.send(Request::Player { uuid: uuid.to_owned(), reply });
    }

    pub fn request_entities(&self, dimension: DimensionType, x: i32, z: i32, reply: Sender<EntitiesResult>) {
        let _ = self.requests.send(Request::Entities { dimension, x, z, reply });
    }

    pub fn write_actors(&self, batch: ActorBatch) {
        self.write(batch.into_writes());
    }

    pub fn save_player(&self, uuid: &str, data: &PlayerData) -> StorageResult<()> {
        let mut batch = WriteBatch::new();
        batch.put(player_key(uuid), &nbtx::to_le_bytes(&data.to_nbt())?);
        self.write(batch);
        Ok(())
    }

    pub fn decode_player(&self, uuid: &str, bytes: Option<Vec<u8>>) -> StorageResult<Option<PlayerData>> {
        let Some(bytes) = bytes else { return Ok(None) };
        let decoded = nbtx::from_le_bytes::<nbtx::Value>(&mut bytes.as_slice())
            .map_err(StorageError::from)
            .and_then(|nbt| PlayerData::from_nbt(&nbt).ok_or(StorageError::Malformed("player data")));
        if decoded.is_err() {
            let _ = self.requests.send(Request::BackupPlayer { key: corrupt_player_key(uuid), bytes });
        }
        decoded.map(Some)
    }

    fn write(&self, batch: WriteBatch) {
        if batch.is_empty() {
            return;
        }
        self.queued_writes.fetch_add(1, Ordering::Relaxed);
        if self.requests.send(Request::Write(batch)).is_err() {
            self.queued_writes.fetch_sub(1, Ordering::Relaxed);
            warn!("dropped a write sent after the level database was closed");
        }
    }

    pub fn save_chunk(&self, dimension: DimensionType, chunk: &Chunk, current_tick: i64) -> StorageResult<()> {
        self.save_chunk_with_ticks(dimension, chunk, &[], chunk.pending_ticks(), current_tick)
    }

    pub fn save_chunk_with_ticks(&self, dimension: DimensionType, chunk: &Chunk, live: &[BlockEntity], ticks: &[PendingTick], current_tick: i64) -> StorageResult<()> {
        self.write(self.codec.encode_chunk(dimension, chunk, live, ticks, current_tick)?);
        Ok(())
    }

    pub fn files(&self) -> std::io::Result<Vec<(PathBuf, u64)>> {
        let mut files = Vec::new();
        if self.in_memory {
            return Ok(files);
        }
        for entry in std::fs::read_dir(self.path.join("db"))? {
            let path = entry?.path();
            let metadata = std::fs::metadata(&path)?;
            if metadata.is_file() && path.file_name().is_some_and(|name| name != "LOCK") {
                files.push((path, metadata.len()));
            }
        }
        for name in ["level.dat", "level.dat_old", "levelname.txt"] {
            let path = self.path.join(name);
            match std::fs::metadata(&path) {
                Ok(metadata) => files.push((path, metadata.len())),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
        }
        files.sort();
        Ok(files)
    }

    pub fn disk_size(&self) -> u64 {
        if self.in_memory {
            return 0;
        }
        std::fs::read_dir(self.path.join("db"))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok()?.metadata().ok())
                    .filter(|metadata| metadata.is_file())
                    .map(|metadata| metadata.len())
                    .sum()
            })
            .unwrap_or(0)
    }

    pub fn save_level_data(&self, data: LevelData) {
        let _ = self.requests.send(Request::LevelData(Box::new(data)));
    }
}

pub struct LevelStorage {
    handle: Arc<StorageHandle>,
    driver: Driver,
}

impl Deref for LevelStorage {
    type Target = Arc<StorageHandle>;

    fn deref(&self) -> &Self::Target {
        &self.handle
    }
}

impl LevelStorage {
    pub fn open(path: impl AsRef<Path>, registry: &BlockRegistry, compression_level: u8) -> StorageResult<Self> {
        let path = path.as_ref().to_path_buf();
        let db_path = path.join("db");
        std::fs::create_dir_all(&db_path)?;
        let options = options(compression_level).create_if_missing(true);
        let db = LevelDb::open(&db_path, options).map_err(database_error)?;
        Self::with_database(db, path, false, registry)
    }

    /// Opens a copy of the given database files, named as in a world's `db` folder. Nothing is read from or written to disk, and there is no level data.
    pub fn open_in_memory<N: AsRef<Path>>(name: impl Into<PathBuf>, files: impl IntoIterator<Item = (N, Vec<u8>)>, registry: &BlockRegistry, compression_level: u8) -> StorageResult<Self> {
        let files = MemFiles::from_named(files).map_err(database_error)?;
        let name = name.into();
        let options = options(compression_level).label(name.display().to_string());
        let db = LevelDb::open_with(files, options).map_err(database_error)?;
        Self::with_database(db, name, true, registry)
    }

    fn with_database(mut db: LevelDb, path: PathBuf, in_memory: bool, registry: &BlockRegistry) -> StorageResult<Self> {
        db.set_queue_writes(true);
        let opened = db.property(Property::NumFilesAtLevel(0));
        db.wait(opened).map_err(database_error)?;

        let (sink, reports) = unbounded();
        let (sender, requests) = unbounded();
        let codec = Arc::new(ChunkCodec::new(registry, sink));
        let queued_writes = Arc::new(AtomicUsize::new(0));
        let driver = Driver::new(db, (!in_memory).then(|| path.clone()), codec.clone(), queued_writes.clone(), requests, reports);
        let handle = Arc::new(StorageHandle {
            path,
            in_memory,
            codec,
            requests: sender,
            queued_writes,
        });
        Ok(Self { handle, driver })
    }

    pub fn handle(&self) -> &Arc<StorageHandle> {
        &self.handle
    }

    pub fn is_abandoned(&self) -> bool {
        Arc::strong_count(&self.handle) == 1 && !self.has_work()
    }

    pub fn load_chunk(&mut self, dimension: DimensionType, definition: DimensionDefinition, x: i32, z: i32) -> StorageResult<Option<Chunk>> {
        let values = self.driver.get_many(chunk_keys(dimension.id(), x, z, definition))?;
        self.codec.decode_chunk(definition, x, z, values)
    }

    pub fn load_entities(&mut self, dimension: DimensionType, x: i32, z: i32) -> StorageResult<Vec<nbtx::Value>> {
        self.driver.load_entities(dimension, x, z)
    }

    pub fn load_player(&mut self, uuid: &str) -> StorageResult<Option<PlayerData>> {
        let bytes = self.driver.get(player_key(uuid))?;
        self.decode_player(uuid, bytes)
    }

    pub fn chunk_positions(&mut self, dimension: DimensionType) -> StorageResult<Vec<(i32, i32)>> {
        self.driver.chunk_positions(dimension)
    }

    pub fn read_level_data(&mut self) -> StorageResult<Option<LevelData>> {
        self.driver.read_level_data()
    }

    pub fn write_level_data(&mut self, data: &LevelData) -> StorageResult<()> {
        self.driver.write_level_data(data)
    }

    pub fn pending_writes(&self) -> usize {
        self.queued_writes.load(Ordering::Relaxed) + self.driver.pending_writes()
    }

    pub fn has_work(&self) -> bool {
        self.driver.has_work()
    }

    pub fn drive_requests(&mut self, deadline: Instant) -> Drive {
        self.driver.drive_requests(deadline)
    }

    pub fn drive_jobs(&mut self, deadline: Instant) -> Drive {
        self.driver.drive_jobs(deadline)
    }

    pub fn hold(&mut self) {
        self.driver.hold();
    }

    pub fn release(&mut self) {
        self.driver.release();
    }

    pub fn is_held(&self) -> bool {
        self.driver.is_held()
    }

    pub fn hold_state(&self) -> HoldState {
        self.driver.hold_state()
    }

    pub fn schedule_compaction(&mut self) -> bool {
        self.driver.schedule_compaction()
    }

    pub fn is_compacting(&self) -> bool {
        self.driver.is_compacting()
    }

    pub fn flush_memtable(&mut self) -> bool {
        self.driver.flush_memtable()
    }

    pub fn flush_blocking(&mut self) -> StorageResult<()> {
        self.driver.flush_blocking()
    }

    pub fn compact_blocking(&mut self) -> StorageResult<()> {
        self.driver.compact_blocking()
    }

    pub fn close(&mut self) -> StorageResult<()> {
        self.driver.release();
        self.driver.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;
    use crate::test_util::Lcg;
    use crate::world_state::WorldState;
    use glam::IVec3;
    use std::time::Duration;

    #[test]
    fn player_reads_answer_through_the_tasks_and_see_earlier_writes() {
        let world = TempWorld::new("player-read");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let (reply, replies) = unbounded();
        storage.request_player("absent", reply.clone());
        let mut batch = WriteBatch::new();
        batch.put(player_key("present"), b"stored");
        storage.write(batch);
        storage.request_player("present", reply);
        settle(&mut storage);
        assert_eq!(replies.try_recv().unwrap().unwrap(), None);
        assert_eq!(replies.try_recv().unwrap().unwrap(), Some(b"stored".to_vec()));
    }

    #[test]
    fn entity_loads_through_the_tasks_match_blocking_loads() {
        let world = TempWorld::new("entity-load");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let actor = |id: i32| {
            let mut tag = nbtx::Compound::new();
            tag.insert("identifier".into(), nbtx::Value::String("minecraft:item".into()));
            tag.insert("Id".into(), nbtx::Value::Int(id));
            nbtx::Value::Compound(tag)
        };
        let entities = [(7, actor(7)), (9, actor(9))];
        let mut batch = ActorBatch::default();
        for (id, nbt) in &entities {
            batch.put_actor(*id, nbt).unwrap();
            batch.delete_actor(*id);
        }
        batch.put_chunk(DimensionType::Overworld, 1, -1, &[7, 9, 11]);
        storage.write_actors(batch);
        let (reply, replies) = unbounded();
        storage.request_entities(DimensionType::Overworld, 1, -1, reply.clone());
        storage.request_entities(DimensionType::Overworld, 5, 5, reply);
        settle(&mut storage);
        let mut answers: Vec<EntitiesResult> = replies.try_iter().collect();
        answers.sort_by_key(|(_, x, ..)| *x);
        let [(first, 1, -1, loaded), (second, 5, 5, empty)] = <[EntitiesResult; 2]>::try_from(answers).unwrap() else {
            panic!("unexpected chunks");
        };
        assert_eq!((first, second), (DimensionType::Overworld, DimensionType::Overworld));
        let loaded = loaded.unwrap().actors;
        assert_eq!(loaded, entities.map(|(id, nbt)| (id, Some(nbt))), "an actor without data is left out");
        let blocking = storage.load_entities(DimensionType::Overworld, 1, -1).unwrap();
        assert_eq!(loaded.into_iter().filter_map(|(_, nbt)| nbt).collect::<Vec<_>>(), blocking);
        assert!(empty.unwrap().actors.is_empty());
    }

    #[test]
    fn flushing_the_memtable_writes_a_table_and_keeps_the_chunk() {
        let world = TempWorld::new("flush-memtable");
        let registry = registry();
        let stone = registry.get_block_id("minecraft:stone").unwrap();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let tables = |path: &Path| {
            std::fs::read_dir(path.join("db"))
                .unwrap()
                .filter(|entry| entry.as_ref().unwrap().path().extension().is_some_and(|extension| extension == "ldb"))
                .count()
        };
        let mut chunk = Chunk::new(0, 0, -4, 24, registry.air().raw(), 1);
        chunk.set_block(1, 2, 3, 0, stone.raw());
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        assert_eq!(tables(&world.0), 0);

        assert!(storage.flush_memtable());
        assert!(!storage.flush_memtable(), "one flush at a time");
        settle(&mut storage);
        assert_eq!(tables(&world.0), 1);
        let loaded = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0)
            .unwrap()
            .expect("chunk was saved");
        assert_eq!(loaded.get_block(1, 2, 3, 0), Some(stone.raw()));
    }

    fn reopened_reads(world: &TempWorld, registry: &BlockRegistry, chunks: &[Chunk], uuid: &str) {
        let mut storage = LevelStorage::open(&world.0, registry, 4).unwrap();
        for original in chunks {
            let loaded = storage
                .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), original.x, original.z)
                .unwrap()
                .expect("chunk survived the drop");
            assert_same(&loaded, original);
        }
        let (reply, replies) = unbounded();
        storage.request_player(uuid, reply);
        settle(&mut storage);
        assert!(replies.try_recv().unwrap().unwrap().is_some(), "player survived the drop");
    }

    fn sample_player() -> PlayerData {
        PlayerData::from_nbt(&nbtx::Value::Compound(nbtx::Compound::new())).unwrap()
    }

    fn sample_chunks(registry: &BlockRegistry) -> Vec<Chunk> {
        let blocks = pool(registry, 20);
        let mut rng = Lcg::new(11);
        (0..3).map(|i| filled_chunk(&mut rng, registry.air().raw(), &blocks, &[1, 2, 7], i, i + 1)).collect()
    }

    #[test]
    fn writes_that_were_driven_to_completion_survive_dropping_without_close() {
        let world = TempWorld::new("drop-driven");
        let registry = registry();
        let chunks = sample_chunks(&registry);
        {
            let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
            for chunk in &chunks {
                storage.save_chunk(DimensionType::Overworld, chunk, 0).unwrap();
            }
            storage.save_player("steve", &sample_player()).unwrap();
            while storage.pending_writes() > 0 {
                storage.drive_requests(Instant::now() + Duration::from_millis(5));
                storage.drive_jobs(Instant::now() + Duration::from_millis(5));
            }
        }
        reopened_reads(&world, &registry, &chunks, "steve");
    }

    #[test]
    fn writes_still_queued_are_submitted_when_the_storage_is_dropped() {
        let world = TempWorld::new("drop-queued");
        let registry = registry();
        let chunks = sample_chunks(&registry);
        {
            let storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
            for chunk in &chunks {
                storage.save_chunk(DimensionType::Overworld, chunk, 0).unwrap();
            }
            storage.save_player("steve", &sample_player()).unwrap();
            assert_eq!(storage.pending_writes(), 4);
        }
        reopened_reads(&world, &registry, &chunks, "steve");
    }

    #[test]
    fn an_unreadable_player_record_is_backed_up_before_it_can_be_overwritten() {
        let world = TempWorld::new("corrupt-player");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let read_and_decode = |storage: &mut LevelStorage| {
            let (reply, replies) = unbounded();
            storage.request_player("someone", reply);
            settle(storage);
            storage.decode_player("someone", replies.try_recv().unwrap().unwrap())
        };
        storage.put(player_key("someone"), vec![1, 2, 3]);
        assert!(read_and_decode(&mut storage).is_err());
        storage.put(player_key("someone"), vec![4]);
        assert!(read_and_decode(&mut storage).is_err());
        settle(&mut storage);
        assert_eq!(storage.get(&corrupt_player_key("someone")).unwrap(), Some(vec![1, 2, 3]));
    }

    fn hold_settled(storage: &mut LevelStorage) -> HoldState {
        storage.hold();
        let deadline = Instant::now() + Duration::from_secs(10);
        while storage.hold_state() == HoldState::Saving && Instant::now() < deadline {
            storage.drive_requests(Instant::now() + Duration::from_millis(5));
            storage.drive_jobs(Instant::now() + Duration::from_millis(5));
        }
        storage.hold_state()
    }

    fn level_data(name: &str) -> LevelData {
        LevelData {
            name: name.into(),
            seed: 1,
            spawn: IVec3::ZERO,
            start_count: 0,
            generator: None,
            chorus: nbtx::Compound::new(),
            state: WorldState::default(),
        }
    }

    fn stone_chunk(registry: &BlockRegistry, x: i32) -> Chunk {
        let mut chunk = Chunk::new(x, 0, -4, 24, registry.air().raw(), 1);
        chunk.set_block(1, 10, 1, 0, registry.get_block_id("minecraft:stone").unwrap().raw());
        chunk
    }

    #[test]
    fn listed_files_have_the_length_written_so_far_while_the_database_is_open() {
        let world = TempWorld::new("listed-lengths");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        storage.save_chunk(DimensionType::Overworld, &stone_chunk(&registry, 0), 0).unwrap();
        storage.flush_blocking().unwrap();
        for (path, length) in storage.files().unwrap() {
            assert_eq!(std::fs::read(&path).unwrap().len() as u64, length, "{}", path.display());
        }
    }

    #[test]
    fn a_held_storage_keeps_its_writes_in_memory_until_it_is_released() {
        let world = TempWorld::new("hold");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        storage.write_level_data(&level_data("before")).unwrap();
        storage.save_chunk(DimensionType::Overworld, &stone_chunk(&registry, 0), 0).unwrap();
        assert_eq!(storage.hold_state(), HoldState::Released);

        assert_eq!(hold_settled(&mut storage), HoldState::Ready);
        assert_eq!(storage.pending_writes(), 0);
        let files = storage.files().unwrap();
        assert!(files.iter().any(|(path, _)| path.ends_with("level.dat")));
        assert!(files.iter().all(|(path, _)| !path.ends_with("LOCK")));

        storage.save_chunk(DimensionType::Overworld, &stone_chunk(&registry, 1), 0).unwrap();
        settle_briefly(&mut storage);
        storage.flush_blocking().unwrap();
        storage.write_level_data(&level_data("during")).unwrap();
        assert!(storage.pending_writes() > 0);
        assert_eq!(storage.files().unwrap(), files);
        assert_eq!(storage.read_level_data().unwrap().unwrap().name, "during");
        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 1, 0).unwrap().is_some());

        storage.release();
        assert_eq!(storage.hold_state(), HoldState::Released);
        storage.flush_blocking().unwrap();
        assert_eq!(storage.pending_writes(), 0);
        assert_ne!(storage.files().unwrap(), files);
        drop(storage);
        let mut reopened = LevelStorage::open(&world.0, &registry, 4).unwrap();
        assert_eq!(reopened.read_level_data().unwrap().unwrap().name, "during");
        assert!(reopened.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 1, 0).unwrap().is_some());
    }

    fn settle_briefly(storage: &mut LevelStorage) {
        for _ in 0..4 {
            storage.drive_requests(Instant::now() + Duration::from_millis(1));
            storage.drive_jobs(Instant::now() + Duration::from_millis(1));
        }
    }

    #[test]
    fn compaction_waits_until_the_hold_is_released() {
        let world = TempWorld::new("hold-compaction");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        storage.save_chunk(DimensionType::Overworld, &stone_chunk(&registry, 0), 0).unwrap();
        assert_eq!(hold_settled(&mut storage), HoldState::Ready);
        let files = storage.files().unwrap();

        assert!(storage.schedule_compaction());
        settle_briefly(&mut storage);
        storage.compact_blocking().unwrap();
        assert!(storage.is_compacting());
        assert_eq!(storage.hold_state(), HoldState::Ready);
        assert_eq!(storage.files().unwrap(), files);

        storage.release();
        settle(&mut storage);
        assert!(!storage.is_compacting());
        assert_ne!(storage.files().unwrap(), files);
    }

    #[test]
    fn a_hold_during_a_compaction_is_ready_once_the_files_stopped_changing() {
        let world = TempWorld::new("hold-running-compaction");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        for x in 0..8 {
            storage.save_chunk(DimensionType::Overworld, &stone_chunk(&registry, x), 0).unwrap();
        }
        storage.flush_blocking().unwrap();
        assert!(storage.schedule_compaction());
        storage.drive_requests(Instant::now() + Duration::from_millis(1));

        assert_eq!(hold_settled(&mut storage), HoldState::Ready);
        let files = storage.files().unwrap();
        for x in 0..200 {
            assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), x % 8, 0).unwrap().is_some());
        }
        settle_briefly(&mut storage);
        assert_eq!(storage.files().unwrap(), files);
    }

    #[test]
    fn a_storage_opens_from_file_contents_without_touching_the_disk() {
        let registry = registry();
        let world = TempWorld::new("in-memory");
        let overworld = DimensionType::Overworld;
        let mut stored = LevelStorage::open(&world.0, &registry, 6).unwrap();
        stored.save_chunk(overworld, &stone_chunk(&registry, 3), 0).unwrap();
        stored.close().unwrap();
        drop(stored);
        let files: Vec<_> = std::fs::read_dir(world.0.join("db"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| (path.file_name().unwrap().to_owned(), std::fs::read(&path).unwrap()))
            .collect();
        std::fs::remove_dir_all(&world.0).unwrap();

        let mut opened = LevelStorage::open_in_memory(&world.0, files, &registry, 6).unwrap();
        let read = opened.load_chunk(overworld, overworld.definition(), 3, 0).unwrap().expect("the chunk");
        assert_same(&read, &stone_chunk(&registry, 3));
        opened.save_chunk(overworld, &stone_chunk(&registry, 4), 0).unwrap();
        opened.write_level_data(&level_data("memory")).unwrap();
        opened.flush_blocking().unwrap();
        let mut positions = opened.chunk_positions(overworld).unwrap();
        positions.sort_unstable();
        assert_eq!(positions, [(3, 0), (4, 0)]);
        assert!(opened.read_level_data().unwrap().is_none());
        assert!(opened.files().unwrap().is_empty());
        drop(opened);
        assert!(!world.0.exists());

        let empty: [(&str, Vec<u8>); 0] = [];
        assert!(LevelStorage::open_in_memory("empty", empty, &registry, 6).is_err());
    }

    #[test]
    fn chunk_positions_list_the_saved_chunks_of_one_dimension() {
        let world = TempWorld::new("chunk-positions");
        let registry = registry();
        let mut storage = LevelStorage::open(&world.0, &registry, 4).unwrap();
        let air = registry.air().raw();
        for (x, z) in [(0, 0), (-3, 7)] {
            storage.save_chunk(DimensionType::Overworld, &Chunk::new(x, z, -4, 24, air, 1), 0).unwrap();
        }
        storage.save_chunk(DimensionType::Nether, &Chunk::new(5, 5, 0, 8, air, 1), 0).unwrap();
        storage.flush_blocking().unwrap();
        storage.save_chunk(DimensionType::Overworld, &Chunk::new(1, -1, -4, 24, air, 1), 0).unwrap();
        let mut overworld = storage.chunk_positions(DimensionType::Overworld).unwrap();
        overworld.sort_unstable();
        assert_eq!(overworld, [(-3, 7), (0, 0), (1, -1)]);
        assert_eq!(storage.chunk_positions(DimensionType::Nether).unwrap(), [(5, 5)]);
    }
}
