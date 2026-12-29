use crate::level::storage::{HoldState, LevelStorage, StorageHandle};
use crate::level::{DefaultLevel, OpenStorages, levels};
use bevy_ecs::prelude::{Event, Resource, World};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    Background,
    Blocking,
}

pub fn save_world(world: &mut World, mode: SaveMode) -> Option<usize> {
    if mode == SaveMode::Blocking {
        crate::actor::storage::finish_actor_loads(world);
    }
    crate::actor::storage::save_all_actors(world);
    world.trigger(LevelSaving);
    world.get_resource::<DefaultLevel>()?;
    match mode {
        SaveMode::Background => Some(levels::save_levels(world)).filter(|saved| *saved > 0),
        SaveMode::Blocking => Some(levels::save_levels_blocking(world)),
    }
}

#[derive(Event, Clone, Copy, Debug)]
pub struct LevelSaving;

#[derive(Event, Clone, Copy, Debug)]
pub struct SaveHeld;

#[derive(Event, Clone, Copy, Debug)]
pub struct SaveResumed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveTicket {
    hold: u64,
    index: usize,
}

pub type SavedFile = (PathBuf, u64);

#[derive(Debug, PartialEq, Eq)]
pub enum SaveQuery {
    NotHeld,
    Saving,
    Ready(Vec<SavedFile>),
    Failed(String),
}

#[derive(Resource, Default)]
pub struct SaveHold {
    holds: u64,
    held: Option<Hold>,
}

struct Hold {
    storages: Vec<Arc<StorageHandle>>,
    tickets: Vec<Option<Result<Vec<SavedFile>, String>>>,
}

impl SaveHold {
    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn defer(&mut self) -> Option<SaveTicket> {
        let hold = self.held.as_mut()?;
        hold.tickets.push(None);
        Some(SaveTicket {
            hold: self.holds,
            index: hold.tickets.len() - 1,
        })
    }

    pub fn complete(&mut self, ticket: SaveTicket, files: Vec<SavedFile>) {
        self.settle(ticket, Ok(files));
    }

    pub fn fail(&mut self, ticket: SaveTicket, error: impl Into<String>) {
        self.settle(ticket, Err(error.into()));
    }

    fn settle(&mut self, ticket: SaveTicket, result: Result<Vec<SavedFile>, String>) {
        if ticket.hold != self.holds {
            return;
        }
        if let Some(slot) = self.held.as_mut().and_then(|hold| hold.tickets.get_mut(ticket.index)) {
            *slot = Some(result);
        }
    }

    pub(crate) fn include(&mut self, storage: &mut LevelStorage) {
        let Some(hold) = self.held.as_mut() else { return };
        if !hold.storages.iter().any(|held| Arc::ptr_eq(held, storage.handle())) {
            storage.hold();
            hold.storages.push(storage.handle().clone());
        }
    }

    pub fn query(&self, open: &OpenStorages) -> SaveQuery {
        let Some(hold) = &self.held else { return SaveQuery::NotHeld };
        for storage in &hold.storages {
            match open.get(storage.path()).map_or(HoldState::Failed, LevelStorage::hold_state) {
                HoldState::Ready => {}
                HoldState::Failed => return SaveQuery::Failed(format!("{} could not be written", storage.path().display())),
                HoldState::Saving | HoldState::Released => return SaveQuery::Saving,
            }
        }
        let mut extra = Vec::new();
        for ticket in &hold.tickets {
            match ticket {
                None => return SaveQuery::Saving,
                Some(Err(error)) => return SaveQuery::Failed(error.clone()),
                Some(Ok(files)) => extra.extend(files.iter().cloned()),
            }
        }
        let mut files = Vec::new();
        for storage in &hold.storages {
            match storage.files() {
                Ok(listed) => files.extend(listed),
                Err(err) => return SaveQuery::Failed(format!("{} could not be listed: {err}", storage.path().display())),
            }
        }
        files.extend(extra);
        SaveQuery::Ready(files)
    }
}

pub fn query_hold(world: &World) -> SaveQuery {
    match (world.get_resource::<SaveHold>(), world.get_resource::<OpenStorages>()) {
        (Some(hold), Some(open)) => hold.query(open),
        _ => SaveQuery::NotHeld,
    }
}

fn set_held(world: &mut World, storages: &[Arc<StorageHandle>], change: fn(&mut LevelStorage)) {
    let Some(mut open) = world.get_resource_mut::<OpenStorages>() else { return };
    for storage in storages {
        if let Some(storage) = open.get_mut(storage.path()) {
            change(storage);
        }
    }
}

pub fn hold_saves(world: &mut World) -> bool {
    if world.get_resource::<SaveHold>().is_none_or(SaveHold::is_held) {
        return false;
    }
    crate::actor::storage::save_all_actors(world);
    world.trigger(LevelSaving);
    levels::save_levels(world);
    let storages = levels::level_storages(world);
    set_held(world, &storages, LevelStorage::hold);
    let mut hold = world.resource_mut::<SaveHold>();
    hold.holds += 1;
    hold.held = Some(Hold { storages, tickets: Vec::new() });
    world.trigger(SaveHeld);
    true
}

pub fn resume_saves(world: &mut World) -> bool {
    let Some(hold) = world.get_resource_mut::<SaveHold>().and_then(|mut hold| hold.held.take()) else {
        return false;
    };
    set_held(world, &hold.storages, LevelStorage::release);
    world.trigger(SaveResumed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::level::chunk::Chunk;
    use crate::level::dimension_type::DimensionType;
    use crate::registry::block_registry::BlockRegistry;
    use bevy_ecs::observer::On;
    use bevy_ecs::prelude::ResMut;
    use chorus_vanilla_data::VanillaBlocks;
    use std::time::{Duration, Instant};

    #[derive(Resource, Default)]
    struct Deferred(Option<SaveTicket>);

    fn wait_until(world: &mut World, done: impl Fn(&LevelStorage) -> bool) {
        let storage = levels::default_storage_mut(world).unwrap();
        let started = Instant::now();
        while !done(storage) {
            assert!(started.elapsed() < Duration::from_secs(10), "timed out");
            storage.drive_requests(Instant::now() + Duration::from_millis(1));
            storage.drive_jobs(Instant::now() + Duration::from_millis(1));
        }
    }

    #[test]
    fn a_background_save_writes_the_level_data_without_unsaved_chunks() {
        let folder = std::env::temp_dir().join(format!("chorus_save_state_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut world = World::new();
        world.insert_resource(BlockRegistry::vanilla());
        let (level, state) = Level::open(&folder, "state", 0, world.resource::<BlockRegistry>(), 1);
        let level = world.spawn((level, state)).id();
        world.insert_resource(DefaultLevel(level));
        levels::default_state_mut(&mut world).time = 6000;

        assert_eq!(save_world(&mut world, SaveMode::Background), None, "no chunk was saved");
        let saved = levels::default_storage_mut(&mut world).unwrap().read_level_data().unwrap().expect("the level data was written");
        assert_eq!(saved.state.time, 6000);

        drop(world);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_held_save_lists_its_files_once_everything_is_written_and_resume_writes_what_was_held() {
        let folder = std::env::temp_dir().join(format!("chorus_save_hold_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut world = World::new();
        world.insert_resource(BlockRegistry::vanilla());
        let (level, _) = Level::open(&folder, "held", 0, world.resource::<BlockRegistry>(), 1);
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));
        world.init_resource::<SaveHold>();
        world.init_resource::<Deferred>();
        world.add_observer(|_: On<SaveHeld>, mut hold: ResMut<SaveHold>, mut deferred: ResMut<Deferred>| deferred.0 = hold.defer());
        let storage = levels::default_level(&world).storage().cloned().unwrap();
        let air = world.resource::<BlockRegistry>().air().raw();

        assert_eq!(query_hold(&world), SaveQuery::NotHeld);
        assert!(hold_saves(&mut world));
        assert!(!hold_saves(&mut world));
        wait_until(&mut world, |storage| storage.hold_state() == HoldState::Ready);
        assert_eq!(query_hold(&world), SaveQuery::Saving);

        let chunk = Chunk::new(4, 4, DimensionType::Overworld.min_sub_chunk_y(), DimensionType::Overworld.sub_chunk_count(), air, 1);
        storage.save_chunk(DimensionType::Overworld, &chunk, 0).unwrap();
        let database = levels::default_storage_mut(&mut world).unwrap();
        assert!(database.schedule_compaction());
        database.drive_requests(Instant::now() + Duration::from_millis(1));
        database.drive_jobs(Instant::now() + Duration::from_millis(1));
        levels::default_level(&world).save_level_data(levels::default_state(&world));

        let ticket = world.resource::<Deferred>().0.expect("the observer deferred the query");
        world.resource_mut::<SaveHold>().complete(ticket, vec![(PathBuf::from("plugin.db"), 7)]);
        let SaveQuery::Ready(files) = query_hold(&world) else { panic!("the hold is ready") };
        assert_eq!(files.last(), Some(&(PathBuf::from("plugin.db"), 7)));
        assert!(files.iter().any(|(path, _)| *path == folder.join("level.dat")));
        let mut listed = storage.files().unwrap();
        listed.push((PathBuf::from("plugin.db"), 7));
        assert_eq!(listed, files);
        let database = levels::default_storage_mut(&mut world).unwrap();
        assert!(database.pending_writes() > 0);
        assert!(database.is_compacting());

        assert!(resume_saves(&mut world));
        assert!(!resume_saves(&mut world));
        assert_eq!(query_hold(&world), SaveQuery::NotHeld);
        world.resource_mut::<SaveHold>().complete(ticket, Vec::new());
        assert!(!world.resource::<SaveHold>().is_held());
        wait_until(&mut world, |storage| storage.pending_writes() == 0 && !storage.is_compacting());
        assert_ne!(storage.files().unwrap(), files[..files.len() - 1]);

        drop(world);
        drop(storage);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
