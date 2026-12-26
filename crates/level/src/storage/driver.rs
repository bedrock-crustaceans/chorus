use super::codec::{ChunkCodec, Unresolved, UnresolvedBlocks, actor_key, chunk_keys, chunk_position, decode_entities, digp_key, player_key};
use super::level_data::{LevelData, read_level_data, write_level_data};
use super::{EntitiesResult, HoldState, LoadResult, PlayerRead, StorageResult, StoredActors, database_error};
use crate::dimension_definition::DimensionDefinition;
use crate::dimension_type::DimensionType;
use bevy_leveldb::{BatchOp, Drive, JobRunner, Lending, LevelDb, ReadOptions, Ticket, TicketValue, WriteBatch};
use bevy_tasks::{AsyncComputeTaskPool, IoTaskPool};
use crossbeam_channel::{Receiver, Sender};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::{Duration, Instant};
use tracing::{error, info};

const BLOCKING_SLICE: Duration = Duration::from_millis(5);
const BLOCKING_POLL: Duration = Duration::from_micros(200);

pub(super) enum Request {
    Load {
        dimension: DimensionType,
        definition: DimensionDefinition,
        x: i32,
        z: i32,
        reply: Sender<LoadResult>,
    },
    Write(WriteBatch),
    Player {
        uuid: String,
        reply: Sender<PlayerRead>,
    },
    Entities {
        dimension: DimensionType,
        x: i32,
        z: i32,
        reply: Sender<EntitiesResult>,
    },
    BackupPlayer {
        key: Vec<u8>,
        bytes: Vec<u8>,
    },
    LevelData(Box<LevelData>),
}

type Values = Vec<Option<Vec<u8>>>;

struct Read {
    ticket: Ticket<Values>,
    held: Vec<(usize, Option<Vec<u8>>)>,
}

impl Read {
    fn patch(held: Vec<(usize, Option<Vec<u8>>)>, mut values: Values) -> Values {
        for (index, value) in held {
            values[index] = value;
        }
        values
    }

    fn take(&mut self, db: &mut LevelDb) -> Option<StorageResult<Values>> {
        let result = db.take(&mut self.ticket)?;
        Some(result.map(|values| Self::patch(std::mem::take(&mut self.held), values)).map_err(database_error))
    }
}

struct PlayerBackup {
    read: Read,
    key: Vec<u8>,
    bytes: Vec<u8>,
}

enum EntityStage {
    Ids(Read),
    Actors(Read),
}

struct EntityLoad {
    stage: EntityStage,
    ids: Vec<i64>,
    dimension: DimensionType,
    x: i32,
    z: i32,
    reply: Sender<EntitiesResult>,
}

struct Decode {
    values: Values,
    definition: DimensionDefinition,
    x: i32,
    z: i32,
    reply: Sender<LoadResult>,
}

struct Load {
    read: Read,
    definition: DimensionDefinition,
    x: i32,
    z: i32,
    reply: Sender<LoadResult>,
}

enum Hold {
    Released,
    Settling { idle: Ticket<()>, failed: bool },
    Draining { failed: bool },
    Settled { failed: bool },
}

enum Compaction {
    Idle,
    Deferred,
    Running(Ticket<()>, Instant),
}

#[derive(Default)]
struct Overlay(HashMap<Vec<u8>, Option<Vec<u8>>>);

impl Overlay {
    fn apply(&mut self, batch: &WriteBatch) {
        for op in batch.iter() {
            match op {
                BatchOp::Put { key, value } => self.0.insert(key.to_vec(), Some(value.to_vec())),
                BatchOp::Delete { key } => self.0.insert(key.to_vec(), None),
            };
        }
    }

    fn take_batch(&mut self) -> WriteBatch {
        let mut batch = WriteBatch::new();
        for (key, value) in std::mem::take(&mut self.0) {
            match value {
                Some(value) => batch.put(key, value),
                None => batch.delete(key),
            }
        }
        batch
    }
}

struct Store {
    db: LevelDb,
    overlay: Overlay,
}

impl Store {
    fn read(&mut self, keys: Vec<Vec<u8>>) -> Read {
        let held = match self.overlay.0.is_empty() {
            true => Vec::new(),
            false => (keys.iter().enumerate()).filter_map(|(index, key)| Some((index, self.overlay.0.get(key)?.clone()))).collect(),
        };
        let ticket = self.db.get_many_with(keys, ReadOptions::default().wait_for_pending_writes(true));
        Read { ticket, held }
    }
}

pub(super) struct Driver {
    store: Store,
    folder: Option<PathBuf>,
    held_level_data: Option<LevelData>,
    codec: Arc<ChunkCodec>,
    queued_writes: Arc<AtomicUsize>,
    requests: Receiver<Request>,
    loads: Vec<Load>,
    decodes: VecDeque<Decode>,
    players: Vec<(Read, Sender<PlayerRead>)>,
    entities: Vec<EntityLoad>,
    backups: Vec<PlayerBackup>,
    writes: Vec<Ticket<()>>,
    compaction: Compaction,
    flush: Option<Ticket<()>>,
    hold: Hold,
    reports: Receiver<Unresolved>,
    pub(super) unresolved: UnresolvedBlocks,
}

fn compute_pool() -> Option<&'static AsyncComputeTaskPool> {
    AsyncComputeTaskPool::try_get().filter(|pool| pool.thread_num() > 0)
}

fn lending_pools() -> Option<(&'static AsyncComputeTaskPool, &'static IoTaskPool)> {
    let io = IoTaskPool::try_get().filter(|pool| pool.thread_num() > 0)?;
    Some((compute_pool()?, io))
}

async fn step_job(mut runner: JobRunner) {
    while runner.step() {
        bevy_tasks::futures_lite::future::yield_now().await;
    }
}

fn first(values: Values) -> Option<Vec<u8>> {
    values.into_iter().next().flatten()
}

fn actor_keys(ids: &[u8]) -> Vec<Vec<u8>> {
    ids.as_chunks::<8>().0.iter().map(|id| actor_key(id)).collect()
}

impl Drop for Driver {
    fn drop(&mut self) {
        while let Ok(request) = self.requests.try_recv() {
            match request {
                Request::Write(batch) => {
                    self.queued_writes.fetch_sub(1, Ordering::Relaxed);
                    self.write(batch);
                }
                Request::LevelData(data) => self.save_level_data(&data),
                _ => {}
            }
        }
        self.release_held();
    }
}

impl Driver {
    pub(super) fn new(db: LevelDb, folder: Option<PathBuf>, codec: Arc<ChunkCodec>, queued_writes: Arc<AtomicUsize>, requests: Receiver<Request>, reports: Receiver<Unresolved>) -> Self {
        Self {
            store: Store { db, overlay: Overlay::default() },
            folder,
            held_level_data: None,
            codec,
            queued_writes,
            requests,
            loads: Vec::new(),
            decodes: VecDeque::new(),
            players: Vec::new(),
            entities: Vec::new(),
            backups: Vec::new(),
            writes: Vec::new(),
            compaction: Compaction::Idle,
            flush: None,
            hold: Hold::Released,
            reports,
            unresolved: UnresolvedBlocks::default(),
        }
    }

    pub(super) fn is_held(&self) -> bool {
        !matches!(self.hold, Hold::Released)
    }

    fn is_quiet(&self) -> bool {
        matches!(self.hold, Hold::Draining { .. } | Hold::Settled { .. })
    }

    pub(super) fn hold_state(&self) -> HoldState {
        match self.hold {
            Hold::Released => HoldState::Released,
            Hold::Settling { .. } | Hold::Draining { .. } => HoldState::Saving,
            Hold::Settled { failed: false } => HoldState::Ready,
            Hold::Settled { failed: true } => HoldState::Failed,
        }
    }

    pub(super) fn hold(&mut self) {
        if self.is_held() {
            return;
        }
        self.submit();
        let idle = self.store.db.wait_idle();
        self.hold = Hold::Settling { idle, failed: false };
    }

    pub(super) fn release(&mut self) {
        if !self.is_held() {
            return;
        }
        self.submit();
        self.release_held();
        if matches!(self.compaction, Compaction::Deferred) {
            self.start_compaction();
        }
    }

    fn release_held(&mut self) {
        self.hold = Hold::Released;
        self.write_overlay();
        if let Some(data) = self.held_level_data.take() {
            self.save_level_data(&data);
        }
    }

    pub(super) fn read_level_data(&mut self) -> StorageResult<Option<LevelData>> {
        self.submit();
        match &self.held_level_data {
            Some(data) => Ok(Some(data.clone())),
            None => self.folder.as_deref().map_or(Ok(None), read_level_data),
        }
    }

    pub(super) fn write_level_data(&mut self, data: &LevelData) -> StorageResult<()> {
        if self.is_held() {
            self.held_level_data = Some(data.clone());
            return Ok(());
        }
        self.folder.as_deref().map_or(Ok(()), |folder| write_level_data(folder, data))
    }

    fn save_level_data(&mut self, data: &LevelData) {
        if let Err(err) = self.write_level_data(data) {
            error!("failed to write the level data of \"{}\": {err}", data.name);
        }
    }

    fn settle_hold(&mut self, drive: Drive) {
        if let Hold::Settling { idle, failed } = &mut self.hold
            && self.writes.is_empty()
            && let Some(result) = self.store.db.take(idle)
        {
            if let Err(err) = &result {
                error!("failed to write the database to disk before holding it: {err}");
            }
            self.hold = Hold::Draining { failed: *failed || result.is_err() };
        } else if let Hold::Draining { failed } = self.hold
            && drive == Drive::Idle
            && self.store.db.lent_jobs() == 0
            && self.store.db.lent_io() == 0
        {
            self.hold = Hold::Settled { failed };
        }
    }

    fn write(&mut self, batch: WriteBatch) {
        if self.is_held() {
            self.store.overlay.apply(&batch);
        } else {
            self.writes.push(self.store.db.write(batch));
        }
    }

    fn write_overlay(&mut self) {
        let batch = self.store.overlay.take_batch();
        if !batch.is_empty() {
            self.writes.push(self.store.db.write(batch));
        }
    }

    pub(super) fn pending_writes(&self) -> usize {
        self.writes.len() + self.store.overlay.0.len()
    }

    pub(super) fn has_work(&self) -> bool {
        let compacting = matches!(self.compaction, Compaction::Running(..));
        !self.requests.is_empty()
            || !self.loads.is_empty()
            || !self.decodes.is_empty()
            || !self.players.is_empty()
            || !self.entities.is_empty()
            || !self.backups.is_empty()
            || !self.writes.is_empty()
            || compacting
            || self.flush.is_some()
            || !self.reports.is_empty()
            || matches!(self.hold, Hold::Settling { .. } | Hold::Draining { .. })
            || (self.store.db.wants_drive() && !matches!(self.hold, Hold::Settled { .. }))
    }

    pub(super) fn drive_requests(&mut self, deadline: Instant) -> Drive {
        self.decode(deadline);
        let drive = self.drive(deadline, LevelDb::drive_requests);
        self.settle_hold(drive);
        if self.requests.is_empty() && self.decodes.is_empty() { drive } else { Drive::Busy }
    }

    pub(super) fn drive_jobs(&mut self, deadline: Instant) -> Drive {
        if self.is_quiet() {
            return Drive::Idle;
        }
        self.drive(deadline, LevelDb::drive_jobs)
    }

    fn drive(&mut self, deadline: Instant, step: fn(&mut LevelDb, Instant) -> Drive) -> Drive {
        self.submit_until(Some(deadline));
        let pools = lending_pools();
        self.store.db.set_lending(match pools {
            None => Lending::Off,
            Some(_) if self.is_quiet() => Lending::JobsAndIo,
            Some(_) => Lending::Everything,
        });
        self.lend(pools);
        let drive = step(&mut self.store.db, deadline);
        self.lend(pools);
        self.collect();
        drive
    }

    fn decode(&mut self, deadline: Instant) {
        while Instant::now() < deadline {
            let Some(Decode { values, definition, x, z, reply }) = self.decodes.pop_front() else { return };
            let _ = reply.send((x, z, self.codec.decode_chunk(definition, x, z, values)));
        }
    }

    fn lend(&mut self, pools: Option<(&AsyncComputeTaskPool, &IoTaskPool)>) {
        let Some((compute, io)) = pools else { return };
        while !self.is_quiet()
            && let Some(runner) = self.store.db.lend_job()
        {
            compute.spawn(step_job(runner)).detach();
        }
        while let Some(runner) = self.store.db.lend_io() {
            io.spawn(async move { runner.run() }).detach();
        }
    }

    pub(super) fn submit(&mut self) {
        self.submit_until(None);
    }

    fn submit_until(&mut self, deadline: Option<Instant>) {
        while deadline.is_none_or(|deadline| Instant::now() < deadline)
            && let Ok(request) = self.requests.try_recv()
        {
            match request {
                Request::Load { dimension, definition, x, z, reply } => {
                    let read = self.store.read(chunk_keys(dimension.id(), x, z, definition));
                    self.loads.push(Load { read, definition, x, z, reply });
                }
                Request::Write(batch) => {
                    self.queued_writes.fetch_sub(1, Ordering::Relaxed);
                    self.write(batch);
                }
                Request::LevelData(data) => self.save_level_data(&data),
                Request::Player { uuid, reply } => {
                    let read = self.store.read(vec![player_key(&uuid)]);
                    self.players.push((read, reply));
                }
                Request::Entities { dimension, x, z, reply } => {
                    let stage = EntityStage::Ids(self.store.read(vec![digp_key(dimension.id(), x, z)]));
                    self.entities.push(EntityLoad {
                        stage,
                        ids: Vec::new(),
                        dimension,
                        x,
                        z,
                        reply,
                    });
                }
                Request::BackupPlayer { key, bytes } => {
                    let read = self.store.read(vec![key.clone()]);
                    self.backups.push(PlayerBackup { read, key, bytes });
                }
            }
        }
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub(super) fn collect(&mut self) {
        let (store, codec, decodes) = (&mut self.store, &self.codec, &mut self.decodes);
        let pool = compute_pool();
        self.loads.retain_mut(|load| {
            let Some(result) = load.read.take(&mut store.db) else { return true };
            let (definition, x, z, reply) = (load.definition, load.x, load.z, load.reply.clone());
            match result {
                Ok(values) => match pool {
                    Some(pool) => {
                        let codec = codec.clone();
                        pool.spawn(async move {
                            let _ = reply.send((x, z, codec.decode_chunk(definition, x, z, values)));
                        })
                        .detach();
                    }
                    None => decodes.push_back(Decode { values, definition, x, z, reply }),
                },
                Err(err) => {
                    let _ = reply.send((x, z, Err(err)));
                }
            }
            false
        });
        self.players.retain_mut(|(read, reply)| {
            let Some(result) = read.take(&mut store.db) else { return true };
            let _ = reply.send(result.map(first));
            false
        });
        self.entities.retain_mut(|load| {
            let (dimension, x, z) = (load.dimension, load.x, load.z);
            let result = match &mut load.stage {
                EntityStage::Ids(read) => match read.take(&mut store.db).map(|result| result.map(first)) {
                    None => return true,
                    Some(Ok(Some(ids))) => {
                        load.ids = ids.as_chunks::<8>().0.iter().map(|id| i64::from_le_bytes(*id)).collect();
                        load.stage = EntityStage::Actors(store.read(actor_keys(&ids)));
                        return true;
                    }
                    Some(Ok(None)) => Ok(StoredActors::default()),
                    Some(Err(err)) => Err(err),
                },
                EntityStage::Actors(read) => match read.take(&mut store.db) {
                    None => return true,
                    Some(values) => values.and_then(decode_entities).map(|entities| StoredActors {
                        ids: std::mem::take(&mut load.ids),
                        entities,
                    }),
                },
            };
            let _ = load.reply.send((dimension, x, z, result));
            false
        });
        let mut backups = Vec::new();
        self.backups.retain_mut(|backup| {
            let Some(result) = backup.read.take(&mut store.db) else { return true };
            match result.map(first) {
                Ok(None) => {
                    let mut batch = WriteBatch::new();
                    batch.put(&backup.key, &backup.bytes);
                    backups.push(batch);
                }
                Ok(Some(_)) => {}
                Err(err) => error!("failed to check for a backup of an unreadable player record: {err}"),
            }
            false
        });
        for batch in backups {
            self.write(batch);
        }
        let (db, hold) = (&mut self.store.db, &mut self.hold);
        self.writes.retain_mut(|ticket| match db.take(ticket) {
            None => true,
            Some(Ok(())) => false,
            Some(Err(err)) => {
                error!("failed to write to disk: {err}");
                if let Hold::Settling { failed, .. } = hold {
                    *failed = true;
                }
                false
            }
        });
        if let Compaction::Running(ticket, started) = &mut self.compaction
            && let Some(result) = db.take(ticket)
        {
            match result {
                Ok(()) => info!("compacted the database in {:.1}s", started.elapsed().as_secs_f64()),
                Err(err) => error!("failed to compact the database: {err}"),
            }
            self.compaction = Compaction::Idle;
        }
        if let Some(ticket) = &mut self.flush
            && let Some(result) = db.take(ticket)
        {
            if let Err(err) = result {
                error!("failed to flush the database: {err}");
            }
            self.flush = None;
        }
        while let Ok(report) = self.reports.try_recv() {
            self.unresolved.report(report);
        }
    }

    fn step_blocking(&mut self) {
        self.store.db.set_lending(Lending::Off);
        let deadline = Instant::now() + BLOCKING_SLICE;
        let drive = match self.is_quiet() {
            true => self.store.db.drive_requests(deadline),
            false => self.store.db.drive(deadline),
        };
        let lent = self.store.db.lent_jobs() + self.store.db.lent_io() > 0;
        if matches!(drive, Drive::At(_)) || (drive == Drive::Idle && lent) {
            std::thread::sleep(BLOCKING_POLL);
        }
    }

    fn wait<T: TicketValue>(&mut self, mut ticket: Ticket<T>) -> StorageResult<T> {
        if !self.is_quiet() {
            return self.store.db.wait(ticket).map_err(database_error);
        }
        loop {
            if let Some(result) = self.store.db.take(&mut ticket) {
                return result.map_err(database_error);
            }
            self.step_blocking();
        }
    }

    pub(super) fn get(&mut self, key: Vec<u8>) -> StorageResult<Option<Vec<u8>>> {
        self.get_many(vec![key]).map(first)
    }

    pub(super) fn get_many(&mut self, keys: Vec<Vec<u8>>) -> StorageResult<Values> {
        self.submit();
        let Read { ticket, held } = self.store.read(keys);
        Ok(Read::patch(held, self.wait(ticket)?))
    }

    pub(super) fn load_entities(&mut self, dimension: DimensionType, x: i32, z: i32) -> StorageResult<Vec<nbtx::Value>> {
        match self.get(digp_key(dimension.id(), x, z))? {
            Some(ids) => decode_entities(self.get_many(actor_keys(&ids))?),
            None => Ok(Vec::new()),
        }
    }

    pub(super) fn chunk_positions(&mut self, dimension: DimensionType) -> StorageResult<Vec<(i32, i32)>> {
        self.submit();
        self.wait_for_writes()?;
        let id = dimension.id();
        let mut positions = HashSet::new();
        let mut entries = self.store.db.iter().read_options(ReadOptions::default().fill_cache(false));
        loop {
            match entries.poll(&mut self.store.db) {
                Poll::Ready(Some(entry)) => positions.extend(chunk_position(id, &entry.map_err(database_error)?.0)),
                Poll::Ready(None) => break,
                Poll::Pending => self.step_blocking(),
            }
        }
        for (key, value) in &self.store.overlay.0 {
            let Some(position) = chunk_position(id, key) else { continue };
            match value {
                Some(_) => positions.insert(position),
                None => positions.remove(&position),
            };
        }
        Ok(positions.into_iter().collect())
    }

    pub(super) fn schedule_compaction(&mut self) -> bool {
        if self.is_compacting() {
            return false;
        }
        if self.is_held() {
            self.compaction = Compaction::Deferred;
        } else {
            self.submit();
            self.start_compaction();
        }
        true
    }

    fn start_compaction(&mut self) {
        info!("compacting the database");
        self.compaction = Compaction::Running(self.store.db.compact_all(), Instant::now());
    }

    pub(super) fn is_compacting(&self) -> bool {
        !matches!(self.compaction, Compaction::Idle)
    }

    pub(super) fn flush_memtable(&mut self) -> bool {
        if self.flush.is_some() || self.is_held() {
            return false;
        }
        self.submit();
        self.flush = Some(self.store.db.flush());
        true
    }

    fn wait_for_writes(&mut self) -> StorageResult<()> {
        let mut result = Ok(());
        for ticket in std::mem::take(&mut self.writes) {
            if let Err(err) = self.wait(ticket) {
                if let Hold::Settling { failed, .. } = &mut self.hold {
                    *failed = true;
                }
                result = result.and(Err(err));
            }
        }
        result
    }

    pub(super) fn flush_blocking(&mut self) -> StorageResult<()> {
        self.submit();
        self.wait_for_writes()
    }

    #[tracing::instrument(name = "level", skip_all)]
    pub(super) fn compact_blocking(&mut self) -> StorageResult<()> {
        self.flush_blocking()?;
        if self.is_held() {
            return Ok(());
        }
        let started = Instant::now();
        let ticket = self.store.db.compact_all();
        self.wait(ticket)?;
        info!("compacted the database in {:.1}s", started.elapsed().as_secs_f64());
        Ok(())
    }

    pub(super) fn close(&mut self) -> StorageResult<()> {
        let flushed = self.flush_blocking();
        let ticket = self.store.db.close();
        flushed.and(self.wait(ticket))
    }
}
