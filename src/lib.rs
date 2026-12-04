use crate::core::config::LevelConfig;
use bevy_app::{App, AppExit, Plugin};
use tracing::{info, warn};

pub mod actor;
pub mod app;
pub mod chat;
pub mod command;
pub mod console;
pub mod debug;
pub mod form;
pub mod format;
pub mod logger;
pub mod loot;
pub mod network;
pub mod player;
pub mod plugins;
pub mod redstone;
pub mod registry;
pub mod resource;
pub mod save;
pub mod schedule;
pub mod server;
pub mod server_auth;
pub mod vanilla;
pub mod world;

pub mod block {
    pub use chorus_block::*;
}

pub mod core {
    pub use chorus_core::*;
}

pub mod entity {
    pub use chorus_entity::*;
}

pub mod item {
    pub use chorus_item::*;
}

pub mod math {
    pub use chorus_math::*;
}

pub mod interaction {
    pub use chorus_interaction::*;
}

pub mod movement {
    pub use chorus_movement::*;
}

pub mod worldgen {
    pub use chorus_worldgen::*;
}

pub mod level {
    pub use chorus_level::*;
}

use core::schedule::*;

pub use app::{RunMode, RunnerPlugin, TaskPoolsPlugin};
pub use plugins::{DefaultPlugins, MinimalPlugins, ServerPlugins, VanillaContentPlugins, VanillaGameplayPlugins, VanillaPlugins};

/// Saves the level, players and actors, compacts the database if configured, and flushes the log.
pub fn shutdown(world: &mut bevy_ecs::prelude::World) {
    let _tag = tracing::info_span!("shutdown").entered();
    let compact = world.get_resource::<LevelConfig>().is_some_and(|level| level.database.shutdown_compaction);
    if let Some(saved) = save::save_world(world, save::SaveMode::Blocking) {
        info!("saved {saved} chunks before exiting");
        if compact && let Some(storage) = world.resource::<level::Level>().storage() {
            info!("compacting the level database before exiting");
            if let Err(err) = storage.compact_blocking() {
                warn!("failed to compact the level database: {err}");
            }
        }
    }
    logger::flush();
    console::shutdown();
}

/// Runs [`shutdown`] in `Last` of the update that writes an [`AppExit`], in every [`RunMode`].
pub struct ShutdownPlugin;

impl Plugin for ShutdownPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(bevy_app::Last, save_on_exit);
    }
}

fn save_on_exit(mut exits: bevy_ecs::prelude::MessageReader<AppExit>, mut commands: bevy_ecs::prelude::Commands) {
    if exits.read().next().is_some() {
        commands.queue(|world: &mut bevy_ecs::prelude::World| shutdown(world));
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::core::config::{Config, ConfigPlugin, ServerConfig, Threads};
    use bevy_app::{PluginGroup, PluginGroupBuilder};
    use bevy_ecs::schedule::Schedules;

    fn with_default_config(group: impl PluginGroup) -> PluginGroupBuilder {
        group.set(ConfigPlugin { config: Some(Config::default()) })
    }

    fn plugin_variants() -> [(&'static str, PluginGroupBuilder); 5] {
        let defaults = || with_default_config(DefaultPlugins);
        let embedded = RunnerPlugin { mode: RunMode::Embedded };
        [
            ("default", defaults().set(embedded)),
            ("embedded", defaults().set(embedded).set(console::ConsolePlugin { stdin: false })),
            ("headless", defaults()),
            ("headless without redstone", defaults().disable::<redstone::RedstonePlugin>()),
            (
                "headless without gameplay features",
                defaults()
                    .disable::<player::combat::CombatPlugin>()
                    .disable::<player::hunger::HungerPlugin>()
                    .disable::<actor::spawning::MobSpawningPlugin>(),
            ),
        ]
    }

    fn initialise_every_schedule<M>(plugins: impl bevy_app::Plugins<M>) -> App {
        let mut app = App::new();
        app.add_plugins(plugins);
        app.finish();
        app.cleanup();
        let labels: Vec<_> = app.world().resource::<Schedules>().iter().map(|(_, schedule)| schedule.label()).collect();
        assert!(!labels.is_empty());
        for label in labels {
            app.world_mut().schedule_scope(label, |world, schedule| {
                schedule.initialize(world).unwrap();
            });
        }
        app
    }

    fn schedule_order(variant: &str, app: &App) -> String {
        use std::fmt::Write;
        let mut schedules: Vec<_> = app.world().resource::<Schedules>().iter().map(|(label, schedule)| (format!("{label:?}"), schedule)).collect();
        schedules.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = String::new();
        for (label, schedule) in schedules {
            writeln!(out, "{variant} | {label} | {}", schedule.systems_len()).unwrap();
            let mut names = std::collections::HashMap::new();
            for (key, system) in schedule.systems().unwrap() {
                writeln!(out, "  system {}", system.name()).unwrap();
                names.insert(key, system.name().to_string());
            }
            let mut conflicts: Vec<String> = schedule
                .graph()
                .conflicting_systems()
                .iter()
                .map(|(a, b, _)| {
                    let mut pair = [names[a].clone(), names[b].clone()];
                    pair.sort();
                    format!("  conflict {} <> {}", pair[0], pair[1])
                })
                .collect();
            conflicts.sort();
            for conflict in conflicts {
                writeln!(out, "{conflict}").unwrap();
            }
        }
        out
    }

    fn systems_per_schedule(app: &App) -> std::collections::BTreeMap<String, Vec<String>> {
        app.world()
            .resource::<Schedules>()
            .iter()
            .map(|(label, schedule)| {
                let mut names: Vec<String> = schedule.systems().unwrap().map(|(_, system)| system.name().to_string()).collect();
                names.sort();
                (format!("{label:?}"), names)
            })
            .collect()
    }

    #[test]
    fn dump_schedule_order_when_requested() {
        let Some(path) = std::env::var_os("CHORUS_SCHEDULE_DUMP") else {
            return;
        };
        let mut out = String::new();
        for (name, group) in plugin_variants() {
            let app = initialise_every_schedule(group);
            out.push_str(&schedule_order(name, &app));
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn every_plugin_variant_initialises_every_schedule_without_a_param_conflict() {
        for (name, group) in plugin_variants() {
            let app = initialise_every_schedule(group);
            assert!(app.world().resource::<Schedules>().iter().any(|(_, schedule)| schedule.systems_len() > 0), "{name}");
        }
    }

    #[test]
    fn every_group_initialises_every_schedule_without_a_param_conflict() {
        let _ = initialise_every_schedule(with_default_config(MinimalPlugins));
        let _ = initialise_every_schedule(with_default_config(ServerPlugins));
        let _ = initialise_every_schedule((with_default_config(ServerPlugins), VanillaContentPlugins));
        let _ = initialise_every_schedule((with_default_config(ServerPlugins), VanillaPlugins));
        let _ = initialise_every_schedule(with_default_config(DefaultPlugins));
    }

    #[test]
    fn default_plugins_hold_the_same_systems_as_server_and_vanilla_plugins() {
        let default = initialise_every_schedule(with_default_config(DefaultPlugins));
        let split = initialise_every_schedule((with_default_config(ServerPlugins), VanillaPlugins));
        assert_eq!(systems_per_schedule(&default), systems_per_schedule(&split));
    }

    macro_rules! each_plugin {
        ($($plugin:ty),* $(,)?) => {
            [$((std::any::type_name::<$plugin>(), (|group: PluginGroupBuilder| group.disable::<$plugin>()) as fn(PluginGroupBuilder) -> PluginGroupBuilder)),*]
        };
    }

    fn default_plugins_one_by_one() -> Vec<(&'static str, fn(PluginGroupBuilder) -> PluginGroupBuilder)> {
        use crate::server_auth::{ServerAuthPlugin, interaction, inventory, movement};
        use crate::{actor::*, player::*, world::*};
        each_plugin![
            ConfigPlugin,
            schedule::TickPlugin,
            SchedulerPlugin,
            app::TaskPoolsPlugin,
            app::RunnerPlugin,
            logger::LogPlugin,
            level::LevelPlugin,
            server::Server,
            registry::Registry,
            server::profile::ProfilePlugin,
            debug::DebugPlugin,
            network::NetworkPlugin,
            network::handler::PacketHandlers,
            command::CommandPlugin,
            form::FormPlugin,
            behavior::BlockBehaviorPlugin,
            block_entity::BlockEntityPlugin,
            container::ContainerPlugin,
            bed::BedPlugin,
            bucket::BucketPlugin,
            fluid::FluidPlugin,
            workbench::WorkbenchPlugin,
            window::WindowPlugin,
            furnace::FurnacePlugin,
            tnt::TntPlugin,
            jukebox::JukeboxPlugin,
            structure::StructurePlugin,
            WorldPlugin,
            projectile::ProjectilePlugin,
            fishing::FishingPlugin,
            retrieval::RetrievalPlugin,
            firework::FireworkPlugin,
            ActorPlugin,
            spawning::MobSpawningPlugin,
            chat::ChatPlugin,
            health::HealthPlugin,
            fall::FallPlugin,
            combat::CombatPlugin,
            hunger::HungerPlugin,
            food::FoodPlugin,
            using::ItemUsePlugin,
            potion::PotionPlugin,
            effect::EffectPlugin,
            wear::WearPlugin,
            shield::ShieldPlugin,
            smash::SmashPlugin,
            crossbow::CrossbowPlugin,
            brush::BrushPlugin,
            riptide::RiptidePlugin,
            network::network::Network,
            redstone::RedstonePlugin,
            chorus_nethernet::NetherNetPlugin,
            ServerAuthPlugin,
            movement::MovementPlugin,
            interaction::InteractionPlugin,
            inventory::InventoryPlugin,
            vanilla::VanillaProtocolPlugin,
            ShutdownPlugin,
            console::ConsolePlugin,
        ]
        .to_vec()
    }

    const REQUIRED_BY_OTHER_PLUGINS: [&str; 2] = ["chorus_core::config::app::ConfigPlugin", "chorus::world::block_entity::BlockEntityPlugin"];

    #[test]
    fn default_plugins_without_any_one_plugin_initialise_every_schedule_without_a_param_conflict() {
        let mut failed = Vec::new();
        for (name, without) in default_plugins_one_by_one() {
            let group = without(with_default_config(DefaultPlugins));
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| initialise_every_schedule(group))).is_err() {
                failed.push(name);
            }
        }
        assert_eq!(failed, REQUIRED_BY_OTHER_PLUGINS);
    }

    #[test]
    fn the_tick_runs_the_phases_in_vanilla_order_with_circuits_after_actors() {
        use bevy_ecs::schedule::ScheduleLabel;
        let mut app = App::new();
        app.add_plugins(with_default_config(DefaultPlugins));
        let expected = [
            schedule::Receive.intern(),
            schedule::Dimensions.intern(),
            schedule::Blocks.intern(),
            schedule::Players.intern(),
            schedule::Actors.intern(),
            redstone::plugin::Circuits.intern(),
            schedule::Finish.intern(),
        ];
        assert_eq!(app.world().resource::<TickOrder>().phases(), expected);
    }

    #[test]
    fn minimal_plugins_hold_the_tick_without_server_plugins() {
        let app = initialise_every_schedule(with_default_config(MinimalPlugins));
        assert!(app.world().contains_resource::<TickClock>());
        assert!(app.world().contains_resource::<Scheduler>());
        assert!(!app.world().contains_resource::<level::Level>());
    }

    mod runner {
        use super::*;
        use bevy_ecs::prelude::{In, MessageWriter, Res, ResMut, Resource, World};
        use bevy_tasks::{AsyncComputeTaskPool, Task};
        use std::time::Duration;

        const TICKS_BEFORE_EXIT: u32 = 3;
        const TICK_LIMIT: u32 = 100;

        struct CountedTask;

        #[derive(Resource, Default)]
        struct Counts {
            ticks: u32,
            task_runs: u32,
        }

        #[derive(Resource)]
        struct Background(Task<u32>);

        fn count_task(_: In<Budget>, mut counts: ResMut<Counts>) -> Wake {
            counts.task_runs += 1;
            Wake::Done
        }

        fn tick(mut counts: ResMut<Counts>, mut scheduler: ResMut<Scheduler>, background: Res<Background>, mut exit: MessageWriter<AppExit>) {
            counts.ticks += 1;
            scheduler.wake::<CountedTask>();
            let done = counts.ticks >= TICKS_BEFORE_EXIT && counts.task_runs > 0 && background.0.is_finished();
            if done {
                exit.write(AppExit::Success);
            } else if counts.ticks >= TICK_LIMIT {
                exit.write(AppExit::error());
            }
        }

        fn app_with(threads: usize, mode: RunMode) -> App {
            let config = Config::default().with(ServerConfig {
                threads: Threads::Count(threads),
                ..ServerConfig::default()
            });
            let mut app = App::new();
            app.add_plugins(MinimalPlugins.set(ConfigPlugin { config: Some(config) }).set(RunnerPlugin { mode }));
            app.init_resource::<Counts>().add_systems(schedule::Finish, tick);
            Scheduler::register::<CountedTask, _>(app.world_mut(), Priority::Background, count_task);
            let background = AsyncComputeTaskPool::get().spawn(async { 1 });
            app.insert_resource(Background(background));
            app
        }

        fn counts(world: &World) -> (u32, u32) {
            let counts = world.resource::<Counts>();
            (counts.ticks, counts.task_runs)
        }

        fn run_loop(threads: usize) {
            assert_eq!(app_with(threads, RunMode::Loop).run(), AppExit::Success);
        }

        #[test]
        fn the_loop_runs_ticks_scheduler_tasks_and_pool_tasks_on_one_thread() {
            run_loop(1);
        }

        #[test]
        fn the_loop_runs_ticks_scheduler_tasks_and_pool_tasks_on_many_threads() {
            run_loop(4);
        }

        #[test]
        fn embedded_mode_runs_scheduler_tasks_in_every_update() {
            let mut app = app_with(1, RunMode::Embedded);
            app.finish();
            app.cleanup();
            app.update();
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 1);
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 2);
        }

        #[test]
        fn manual_mode_leaves_scheduler_tasks_to_the_caller() {
            let mut app = app_with(1, RunMode::Manual);
            app.finish();
            app.cleanup();
            app.world_mut().resource_mut::<Scheduler>().wake::<CountedTask>();
            app.update();
            assert_eq!(counts(app.world()).1, 0);
            run_tasks(app.world_mut(), std::time::Instant::now() + Duration::from_secs(1));
            assert_eq!(counts(app.world()).1, 1);
        }
    }

    #[test]
    fn writing_app_exit_saves_the_level_in_the_same_update() {
        use crate::level::dimension_type::DimensionType;
        use crate::registry::block_registry::BlockRegistry;
        use crate::worldgen::void::VoidGenerator;
        use bevy_ecs::system::RunSystemOnce;

        let directory = std::env::temp_dir().join(format!("chorus_shutdown_save_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut app = App::new();
        app.add_plugins((with_default_config(MinimalPlugins).set(RunnerPlugin { mode: RunMode::Manual }), ShutdownPlugin));
        app.finish();
        app.cleanup();
        app.world_mut().run_system_once(BlockRegistry::init).unwrap();
        let registry = app.world().resource::<BlockRegistry>();
        let (air, stone) = (registry.air(), registry.get_block_id("minecraft:stone").unwrap());
        let mut level = level::Level::open(&directory, "test", 0, registry, 1);
        level.insert_dimension(
            DimensionType::Overworld,
            VoidGenerator {
                biome: 1,
                air_id: air,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        let overworld = level.overworld_mut();
        overworld.request_chunk(0, 0);
        while overworld.get_chunk(0, 0).is_none() {
            overworld.tick();
            std::thread::yield_now();
        }
        assert!(overworld.set_block(1, 64, 1, 0, stone));
        let storage = level.storage().cloned().expect("storage opens");
        app.insert_resource(level);
        assert!(app.world().resource::<level::Level>().unsaved_count() > 0);

        app.world_mut().write_message(AppExit::Success);
        app.update();

        assert_eq!(app.world().resource::<level::Level>().unsaved_count(), 0);
        let saved = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, 0)
            .unwrap()
            .expect("chunk was saved");
        assert_eq!(saved.get_block(1, 64, 1, 0), Some(stone));
        drop(app);
        drop(storage);
        let _ = std::fs::remove_dir_all(directory);
    }
}
