use crate::core::config::Interval;
use crate::core::config::LevelConfig;
use crate::level::Level;
use crate::level::dimension_type::DimensionType;
use crate::level::generators::{DimensionGenerators, GeneratorContext, SeedParser, SpawnFinder, SpawnStep};
use crate::level::level::{LightTask, PollGenerationTask, ReleaseGenerationTask};
use crate::level::world_state::WorldState;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{FinishStage, Receive, ReceiveStage};
use bevy_app::{App, AppExit, Plugin, Startup, Update};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, In, IntoScheduleConfigs, Local, Mut, Res, ResMut, Resource, SystemSet, World, not, resource_exists};
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool};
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
            .init_resource::<CommandRegistry>();
    }
}

pub trait AppRegistryExt {
    fn register_block(&mut self, definition: impl Into<atomicow::CowArc<'static, chorus_block::block_definition::BlockDefinition>>) -> &mut Self;
    fn register_command(&mut self, command: impl Into<atomicow::CowArc<'static, crate::command::command_definition::CommandDefinition>>) -> &mut Self;
    fn add_command(&mut self, command: crate::command::Command) -> &mut Self;
    fn register_item(&mut self, item: item_registry::CustomItem) -> &mut Self;
    fn register_actor(&mut self, kind: crate::actor::kind::ActorKind) -> &mut Self;
    fn register_client_actor(&mut self, actor: crate::actor::identifiers::ClientActor) -> &mut Self;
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

        app.add_systems(
            Startup,
            (
                crate::command::permission::init_permissions,
                open_level.run_if(not(resource_exists::<Level>)).in_set(StartupStage::Open),
                add_default_dimensions.in_set(StartupStage::Defaults),
            ),
        )
        .configure_sets(Startup, (StartupStage::Open, StartupStage::Dimensions, StartupStage::Defaults).chain())
        .add_systems(Update, Level::queue_poll_generation)
        .add_systems(Receive, crate::server::pregen::Pregen::run.after(crate::server::Server::start_tick).in_set(ReceiveStage::Start))
        .add_systems(Finish, (sync_world_state, autosave, compact_level).chain().in_set(FinishStage::End));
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

fn compact_level(level: Option<Res<Level>>, settings: Res<LevelConfig>, mut last: Local<Option<Instant>>) {
    let Some(level) = level else { return };
    let storages = level.storages();
    for storage in &storages {
        storage.step_compaction();
    }
    if interval_elapsed(&mut last, settings.database.auto_compaction) {
        for storage in storages {
            let _ = storage.schedule_compaction();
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
    let mut level = Level::open(path, &settings.name, settings.seed.parse_with(seed_parser.0), &registry, settings.database.compression);
    level.set_chunk_saving(settings.chunk_saving);
    level.set_retention_budget(settings.retention_budget);
    level.set_lookahead(settings.lookahead);
    level.set_chunk_cache(settings.chunk_cache);
    commands.insert_resource(*level.world_state());
    commands.insert_resource(crate::world::behavior::RandomTickRng::new(level.seed as u64));
    commands.insert_resource(level);
}

fn sync_world_state(state: Res<WorldState>, mut level: ResMut<Level>) {
    if state.is_changed() {
        level.set_world_state(*state);
    }
}

pub fn add_default_dimensions(world: &mut World) {
    let start_count = world.resource::<Level>().start_count;
    world.resource_mut::<crate::server::ServerState>().set_unique_id_base(start_count);
    let search = world.resource_scope(|world, mut level: Mut<Level>| {
        let generators = world.resource::<DimensionGenerators>();
        let blocks = world.resource::<BlockRegistry>();
        let mut search = None;
        for dimension_type in DimensionType::ALL {
            if level.has_dimension(dimension_type.into()) {
                continue;
            }
            let unresolved = level.is_new() || level.spawn.y == UNSET_SPAWN_Y;
            let seed = level.seed;
            let mut context = GeneratorContext {
                dimension_type,
                seed,
                blocks,
                level: &mut level,
            };
            let dimension = match generators.build(&mut context) {
                Ok(dimension) => dimension,
                Err(err) => {
                    error!("cannot build the {}: {err}", dimension_type.name());
                    return Err(());
                }
            };
            if dimension_type == DimensionType::Overworld && unresolved {
                search = generators.spawn_finder(&context).map(|finder| SpawnSearch {
                    finder,
                    started: Instant::now(),
                    found: None,
                });
            }
            level.add_dimension(dimension);
        }
        Ok(search)
    });
    match search {
        Ok(Some(search)) => {
            world.insert_resource(search);
            world.resource_mut::<Scheduler>().wake::<SpawnSearchTask>();
            await_spawn_search(world);
        }
        Ok(None) => {}
        Err(()) => {
            world.write_message(AppExit::error());
            return;
        }
    }
    let level = world.resource::<Level>();
    let _tag = tracing::info_span!("level").entered();
    info!("\"{}\" spawn at {}", level.name, level.spawn);
    level.save_level_data();
}

struct SpawnSearchTask;

#[derive(Resource)]
struct SpawnSearch {
    finder: Box<dyn SpawnFinder>,
    started: Instant,
    found: Option<SpawnStep>,
}

fn search_spawn(budget: In<Budget>, mut level: ResMut<Level>, search: Option<ResMut<SpawnSearch>>) -> Wake {
    let Some(mut search) = search else { return Wake::Done };
    let Some(dimension) = level.dimension_mut(DimensionType::Overworld.into()) else {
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
            level.spawn = spawn;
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
            .insert_resource(BlockRegistry::new())
            .insert_resource(Level::in_memory("generators", 7));
        Scheduler::register::<SpawnSearchTask, _>(app.world_mut(), Priority::Background, search_spawn);
        app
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

        let level = app.world().resource::<Level>();
        assert!(DimensionType::ALL.iter().all(|dimension| level.has_dimension((*dimension).into())));
        assert_eq!(level.spawn, IVec3::new(4, 70, -2));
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
        assert!(!app.world().resource::<Level>().has_dimension(DimensionType::Nether.into()));
    }
}
