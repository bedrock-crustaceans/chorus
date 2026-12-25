use crate::core::config::Interval;
use crate::core::config::LevelConfig;
use crate::level::dimension_type::DimensionType;
use crate::level::generators::{DimensionGenerators, GeneratorContext, SeedParser, SpawnFinder, SpawnStep};
use crate::level::level::{LightTask, PollGenerationTask, ReleaseGenerationTask};
use crate::level::world_state::WorldState;
use crate::level::{DefaultLevel, Dimension, DimensionAccessMut, DimensionsMut, InLevel, Level, LevelDimensions, LevelsMut, OpenStorages, levels};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{FinishStage, Receive, ReceiveStage};
use bevy_app::{App, AppExit, Plugin, Startup, Update};
use bevy_ecs::prelude::{Changed, Commands, In, IntoScheduleConfigs, Local, Query, Res, ResMut, Resource, SystemSet, World, not, resource_exists};
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool};
use camera_registry::{CameraPreset, CameraRegistry};
use chorus_core::schedule::{Budget, Finish, Priority, Scheduler, Wake, run_tasks};
use chorus_level::storage::UNSET_SPAWN_Y;
use command_registry::CommandRegistry;
use item_registry::ItemRegistry;
use recipe_registry::RecipeRegistry;
use std::path::Path;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

const SPAWN_SEARCH_LIMIT: Duration = Duration::from_secs(120);
const SPAWN_SEARCH_POLL: Duration = Duration::from_millis(1);
const SPAWN_SEARCH_SLICE: Duration = Duration::from_millis(50);
const POOL_TICKS: usize = 100;

pub mod camera_registry;
pub mod command_registry;
pub mod stored;

pub use chorus_block::block_registry;
pub use chorus_item::item_registry;
pub use chorus_item::recipe_registry;

pub struct Registry;

pub struct RegistriesPlugin;

impl Plugin for RegistriesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockRegistry>()
            .init_resource::<ItemRegistry>()
            .init_resource::<RecipeRegistry>()
            .init_resource::<CommandRegistry>()
            .init_resource::<CameraRegistry>();
    }
}

pub trait AppRegistryExt {
    fn register_block(&mut self, definition: impl Into<atomicow::CowArc<'static, chorus_block::block_definition::BlockDefinition>>) -> &mut Self;
    fn register_command(&mut self, command: impl Into<atomicow::CowArc<'static, crate::command::command_definition::CommandDefinition>>) -> &mut Self;
    fn add_command(&mut self, command: crate::command::Command) -> &mut Self;
    fn register_item(&mut self, item: item_registry::CustomItem) -> &mut Self;
    fn register_actor(&mut self, kind: crate::actor::kind::ActorKind) -> &mut Self;
    fn register_client_actor(&mut self, actor: crate::actor::identifiers::ClientActor) -> &mut Self;
    fn register_camera_preset(&mut self, preset: CameraPreset) -> &mut Self;
}

impl AppRegistryExt for App {
    fn register_block(&mut self, definition: impl Into<atomicow::CowArc<'static, chorus_block::block_definition::BlockDefinition>>) -> &mut Self {
        self.world_mut().get_resource_or_init::<BlockRegistry>().register(definition);
        self
    }

    fn register_command(&mut self, command: impl Into<atomicow::CowArc<'static, crate::command::command_definition::CommandDefinition>>) -> &mut Self {
        self.world_mut().get_resource_or_init::<CommandRegistry>().register(command);
        self
    }

    fn add_command(&mut self, command: crate::command::Command) -> &mut Self {
        let definition = command.build(self.world_mut());
        self.world_mut().get_resource_or_init::<CommandRegistry>().register_dynamic(definition);
        self
    }

    fn register_item(&mut self, item: item_registry::CustomItem) -> &mut Self {
        self.world_mut().get_resource_or_init::<ItemRegistry>().register_item(item);
        self
    }

    fn register_actor(&mut self, kind: crate::actor::kind::ActorKind) -> &mut Self {
        self.world_mut().get_resource_or_init::<crate::actor::kind::ActorRegistry>().register(kind);
        self
    }

    fn register_client_actor(&mut self, actor: crate::actor::identifiers::ClientActor) -> &mut Self {
        self.world_mut().get_resource_or_init::<crate::actor::kind::ActorRegistry>().register_client(actor);
        self
    }

    fn register_camera_preset(&mut self, preset: CameraPreset) -> &mut Self {
        self.world_mut().get_resource_or_init::<CameraRegistry>().register(preset);
        self
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StartupStage {
    Open,
    Dimensions,
    Defaults,
}

impl Plugin for Registry {
    fn build(&self, app: &mut App) {
        app.init_resource::<crate::save::SaveHold>();
        Scheduler::register::<SpawnSearchTask, _>(app.world_mut(), Priority::Background, search_spawn);
        Scheduler::register::<PollGenerationTask, _>(app.world_mut(), Priority::Background, Level::poll_generation);
        Scheduler::register::<ReleaseGenerationTask, _>(app.world_mut(), Priority::Background, Level::release_generation);
        Scheduler::register::<LightTask, _>(app.world_mut(), Priority::Background, Level::light_chunks);
        OpenStorages::register_tasks(app.world_mut());

        app.add_systems(
            Startup,
            (
                crate::command::permission::init_permissions,
                open_level.run_if(not(resource_exists::<DefaultLevel>)).in_set(StartupStage::Open),
                add_default_dimensions.in_set(StartupStage::Defaults),
            ),
        )
        .configure_sets(Startup, (StartupStage::Open, StartupStage::Dimensions, StartupStage::Defaults).chain())
        .add_systems(Update, Level::queue_poll_generation)
        .add_systems(Receive, crate::server::pregen::Pregen::run.after(crate::server::Server::start_tick).in_set(ReceiveStage::Start))
        .add_systems(Finish, (sync_current_tick, autosave, flush_memtables, OpenStorages::wake_tasks).chain().in_set(FinishStage::End));
    }
}

pub const WORLDS_DIRECTORY: &str = "worlds";
fn interval_elapsed(last: &mut Option<Instant>, interval: Interval) -> bool {
    let Some(interval) = interval.get() else { return false };
    let last = last.get_or_insert_with(Instant::now);
    if last.elapsed() < interval {
        return false;
    }
    *last = Instant::now();
    true
}

fn flush_memtables(mut open: ResMut<OpenStorages>, settings: Res<LevelConfig>, mut last: Local<Option<Instant>>) {
    if interval_elapsed(&mut last, settings.database.auto_compaction) {
        for storage in open.iter_mut() {
            storage.flush_memtable();
        }
    }
}

fn autosave(world: &mut World, mut last: Local<Option<Instant>>) {
    if !interval_elapsed(&mut last, world.resource::<LevelConfig>().autosave) {
        return;
    }
    if let Some(saved) = crate::save::save_world(world, crate::save::SaveMode::Background) {
        let _tag = tracing::info_span!("level").entered();
        info!("autosaved {saved} chunks");
    }
}

pub fn open_level(mut commands: Commands, registry: Res<BlockRegistry>, settings: Res<LevelConfig>, seed_parser: Res<SeedParser>) {
    let path = Path::new(WORLDS_DIRECTORY).join(&settings.name);
    let (mut level, state) = Level::open(path, &settings.name, settings.seed.parse_with(seed_parser.0), &registry, settings.database.compression);
    level.set_chunk_saving(settings.chunk_saving);
    level.set_retention_budget(settings.retention_budget);
    level.set_lookahead(settings.lookahead);
    level.set_chunk_cache(settings.chunk_cache);
    commands.insert_resource(crate::world::behavior::RandomTickRng::new(level.seed as u64));
    let level = commands.spawn((level, state)).id();
    commands.insert_resource(DefaultLevel(level));
}

fn sync_current_tick(levels: Query<(&WorldState, &LevelDimensions), Changed<WorldState>>, mut dimensions: Query<&mut Dimension>) {
    for (state, level_dimensions) in &levels {
        for entity in level_dimensions.entities() {
            if let Ok(mut dimension) = dimensions.get_mut(*entity) {
                dimension.set_current_tick(state.world_ticks);
            }
        }
    }
}

pub fn add_default_dimensions(world: &mut World) {
    let entity = world.resource::<DefaultLevel>().0;
    let start_count = levels::default_level(world).start_count;
    world.resource_mut::<crate::server::ServerState>().set_unique_id_base(start_count);
    let mut level = world.entity_mut(entity).take::<Level>().expect("the default level exists");
    let missing: Vec<DimensionType> = DimensionType::ALL
        .into_iter()
        .filter(|dimension_type| levels::dimension(world, (*dimension_type).into()).is_none())
        .collect();
    let built = {
        let generators = world.resource::<DimensionGenerators>();
        let blocks = world.resource::<BlockRegistry>();
        let mut search = None;
        let mut dimensions = Vec::new();
        let mut failed = false;
        for dimension_type in missing {
            let unresolved = level.is_new() || level.spawn.y == UNSET_SPAWN_Y;
            let seed = level.seed;
            let mut context = GeneratorContext {
                dimension_type,
                seed,
                blocks,
                level: &mut level,
            };
            match generators.build(&mut context) {
                Ok(dimension) => {
                    if dimension_type == DimensionType::Overworld && unresolved {
                        search = generators.spawn_finder(&context).map(|finder| SpawnSearch {
                            finder,
                            started: Instant::now(),
                            found: None,
                        });
                    }
                    dimensions.push(dimension);
                }
                Err(err) => {
                    error!("cannot build the {}: {err}", dimension_type.name());
                    failed = true;
                    break;
                }
            }
        }
        (!failed).then_some((dimensions, search))
    };
    world.entity_mut(entity).insert(level);
    let Some((dimensions, search)) = built else {
        world.write_message(AppExit::error());
        return;
    };
    for dimension in dimensions {
        world.spawn((dimension, InLevel(entity)));
    }
    if let Some(search) = search {
        world.insert_resource(search);
        world.resource_mut::<Scheduler>().wake::<SpawnSearchTask>();
        await_spawn_search(world);
    }
    let level = levels::default_level(world);
    let _tag = tracing::info_span!("level").entered();
    info!("\"{}\" spawn at {}", level.name, level.spawn);
    level.save_level_data(levels::default_state(world));
}

struct SpawnSearchTask;

#[derive(Resource)]
struct SpawnSearch {
    finder: Box<dyn SpawnFinder>,
    started: Instant,
    found: Option<SpawnStep>,
}

fn search_spawn(budget: In<Budget>, mut levels: LevelsMut, mut dimensions: DimensionsMut, search: Option<ResMut<SpawnSearch>>) -> Wake {
    let Some(mut search) = search else { return Wake::Done };
    let Some(dimension) = dimensions.dimension_mut(DimensionType::Overworld.into()) else {
        search.found = Some(SpawnStep::NotFound);
        return Wake::Done;
    };
    let step = search.finder.step(dimension, *budget);
    match step {
        SpawnStep::Searching if search.started.elapsed() < SPAWN_SEARCH_LIMIT => Wake::after(SPAWN_SEARCH_POLL),
        SpawnStep::Searching => {
            warn!("the spawn search did not finish within {} seconds", SPAWN_SEARCH_LIMIT.as_secs());
            search.found = Some(SpawnStep::NotFound);
            Wake::Done
        }
        SpawnStep::Found(spawn) => {
            levels.default_mut().spawn = spawn;
            search.found = Some(step);
            Wake::Done
        }
        SpawnStep::NotFound => {
            search.found = Some(step);
            Wake::Done
        }
    }
}

fn await_spawn_search(world: &mut World) {
    while world.resource::<SpawnSearch>().found.is_none() {
        tick_task_pools();
        run_tasks(world, Instant::now() + SPAWN_SEARCH_SLICE);
        let now = Instant::now();
        if let Some(wake) = world.resource_mut::<Scheduler>().next_wake()
            && wake > now
        {
            std::thread::sleep(wake.duration_since(now).min(SPAWN_SEARCH_SLICE));
        }
    }
    world.remove_resource::<SpawnSearch>();
}

fn tick_task_pools() {
    let pools = [
        ComputeTaskPool::try_get().map(|pool| &**pool),
        AsyncComputeTaskPool::try_get().map(|pool| &**pool),
        IoTaskPool::try_get().map(|pool| &**pool),
    ];
    for pool in pools.into_iter().flatten() {
        pool.with_local_executor(|executor| (0..POOL_TICKS).all(|_| executor.try_tick()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::generators::AppGeneratorExt;
    use crate::level::generators::DimensionGenerators;
    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use chorus_core::schedule::SchedulerPlugin;
    use glam::IVec3;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(SchedulerPlugin)
            .init_resource::<DimensionGenerators>()
            .init_resource::<crate::server::ServerState>()
            .insert_resource(BlockRegistry::new());
        let level = app.world_mut().spawn(Level::in_memory("generators", 7)).id();
        app.world_mut().insert_resource(DefaultLevel(level));
        Scheduler::register::<SpawnSearchTask, _>(app.world_mut(), Priority::Background, search_spawn);
        app
    }

    #[test]
    fn chunks_load_and_save_through_the_storage_tasks_on_the_scheduler() {
        use crate::level::storage::StorageRequestsTask;
        use crate::level::{Dimension, DimensionId};
        use crate::worldgen::void::VoidGenerator;
        use bevy_ecs::system::RunSystemOnce;
        use chorus_core::math::BlockPos;
        use chorus_core::schedule::run_tasks;
        use chorus_vanilla_data::VanillaBlocks;

        bevy_tasks::ComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        bevy_tasks::IoTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let directory = |index: i32| std::env::temp_dir().join(format!("chorus_storage_tasks_{index}_{}", std::process::id()));
        let mut app = App::new();
        app.add_plugins(SchedulerPlugin).add_systems(Update, OpenStorages::wake_tasks);
        OpenStorages::register_tasks(app.world_mut());
        app.world_mut().run_system_once(BlockRegistry::init).unwrap();
        let registry = app.world().resource::<BlockRegistry>();
        let (air, stone) = (registry.air(), registry.get_block_id("minecraft:stone").unwrap());
        let mut dimensions = Vec::new();
        for index in 0..2 {
            let _ = std::fs::remove_dir_all(directory(index));
            let (level, _) = Level::open(directory(index), "storage", 0, app.world().resource::<BlockRegistry>(), 1);
            let level = app.world_mut().spawn(level).id();
            let generator = VoidGenerator {
                biome: 1,
                air_id: air.raw(),
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            };
            let storage = app.world().get::<Level>(level).unwrap().storage().cloned().unwrap();
            let mut dimension = Dimension::new(DimensionType::Overworld, generator).with_world_id(DimensionId(100 + index)).with_storage(storage);
            dimension.request_chunk(0, 0);
            dimensions.push(app.world_mut().spawn(dimension).id());
        }

        let give_up = Instant::now() + Duration::from_secs(30);
        let run_until = |app: &mut App, done: &dyn Fn(&mut World) -> bool| {
            while !done(app.world_mut()) {
                assert!(Instant::now() < give_up, "the storage tasks stalled");
                app.update();
                run_tasks(app.world_mut(), Instant::now() + Duration::from_millis(5));
            }
        };
        for &entity in &dimensions {
            run_until(&mut app, &|world| {
                let mut dimension = world.get_mut::<Dimension>(entity).unwrap();
                dimension.tick();
                dimension.get_chunk(0, 0).is_some()
            });
            let mut dimension = app.world_mut().get_mut::<Dimension>(entity).unwrap();
            assert!(dimension.set_block(BlockPos::new(1, 64, 1), 0, stone));
        }
        for entity in dimensions {
            app.world_mut().despawn(entity);
        }
        run_until(&mut app, &|world| world.resource::<OpenStorages>().iter().all(|storage| !storage.has_work()));
        assert!(app.world().resource::<Scheduler>().stats::<StorageRequestsTask>().runs > 0);

        let storages: Vec<_> = app.world_mut().resource_mut::<OpenStorages>().into_inner().iter_mut().collect();
        assert_eq!(storages.len(), 2);
        for storage in storages {
            assert_eq!(storage.pending_writes(), 0);
            let saved = storage
                .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0)
                .unwrap()
                .expect("chunk was saved");
            assert_eq!(saved.get_block(1, 64, 1, 0), Some(stone.raw()));
        }
        drop(app);
        for index in 0..2 {
            let _ = std::fs::remove_dir_all(directory(index));
        }
    }

    #[test]
    fn missing_dimensions_are_void_and_the_spawn_comes_from_the_overworld_finder_on_the_scheduler() {
        let mut app = app();
        app.set_spawn_finder(DimensionType::Overworld, |context| {
            let mut steps = context.seed;
            move |_: &mut _, _| {
                steps -= 1;
                if steps > 0 { SpawnStep::Searching } else { SpawnStep::Found(IVec3::new(4, 70, -2)) }
            }
        });
        add_default_dimensions(app.world_mut());

        assert!(DimensionType::ALL.iter().all(|dimension| levels::dimension(app.world(), (*dimension).into()).is_some()));
        assert_eq!(levels::default_level(app.world()).spawn, IVec3::new(4, 70, -2));
        assert_eq!(app.world().resource::<Scheduler>().stats::<SpawnSearchTask>().runs, 7);
        assert!(!app.world().contains_resource::<SpawnSearch>());
    }

    #[test]
    fn a_generator_that_cannot_be_built_exits_with_an_error() {
        let mut app = app();
        app.try_set_generator(DimensionType::Nether, |_| Err::<crate::level::generator::stock::void::VoidGenerator, _>("broken"));
        add_default_dimensions(app.world_mut());

        let exits: Vec<AppExit> = app.world_mut().resource_mut::<Messages<AppExit>>().drain().collect();
        assert_eq!(exits, [AppExit::error()]);
        assert!(levels::dimension(app.world(), DimensionType::Nether.into()).is_none());
    }
}
